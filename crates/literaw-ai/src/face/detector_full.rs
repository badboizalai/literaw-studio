//! SPEC-M03 Q4 / T-M03-09 — Đánh giá BlazeFace full-range (192², 2304 anchor) cho ảnh nhóm.
//! Chỉ biên dịch dưới feature `face-full-range` và chỉ chấp nhận entry lock `dev_only: true`,
//! `ship: false` (không ship ở 1.0).
//!
//! Tham số anchor lấy từ `face_detection_full_range.pbtxt` của MediaPipe
//! (Copyright The MediaPipe Authors, Apache-2.0, commit 79bd85e): `input=192`, `num_layers=1`,
//! `strides=[4]`, `anchor_offset=0.5`, `aspect_ratios=[1.0]`, `fixed_anchor_size=true`,
//! `interpolated_scale_aspect_ratio=0.0` → lưới 48×48 × 1 = 2304 anchor.
#![forbid(unsafe_code)]

use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::{
    AnalysisSource, AnalysisSpace, DetTile, Detection, FaceDetector, FaceError, Letterbox, PointN,
    TileRect, decode_blazeface, letterbox, multiscale, tile_grid, weighted_nms,
};
use crate::{
    runtime::{AiError, LockEntry, TensorOwned, TensorView},
    service::{InferRequest, InferenceService, Priority},
};

const INPUT: u32 = 192;
const GRID: u16 = 48; // 192 / stride(4)
const ANCHORS: usize = 2304; // 48 * 48 * 1
const COORDS: usize = 16;
const MAX_BATCH: usize = 16;
const COARSE_EDGE: u32 = 2048;
const TILE: u32 = 512;
const NMS_IOU: f32 = 0.3;

/// 2304 tâm anchor chuẩn hóa của BlazeFace full-range (lưới 48×48, stride 4 trên đầu vào 192²).
#[must_use]
pub fn ssd_anchors_full_range() -> Vec<PointN> {
    let mut anchors = Vec::with_capacity(ANCHORS);
    let center = |i: u16| (f32::from(i) + 0.5) / f32::from(GRID);
    for y in 0..GRID {
        let cy = center(y);
        for x in 0..GRID {
            anchors.push(PointN {
                x: center(x),
                y: cy,
            });
        }
    }
    anchors
}

/// BlazeFace full-range (`dev_only`, Q4), đầu vào 192² chuẩn hóa [−1, 1].
pub struct BlazeFaceFull {
    service: Arc<InferenceService>,
    input: String,
    regressors: String,
    scores: String,
    batch: usize,
    anchors: Vec<PointN>,
    priority: Priority,
    det_threshold: f32,
}

impl BlazeFaceFull {
    pub const MODEL_ID: &'static str = "mediapipe-face-detector-full";
    pub const INPUT_SIZE: u32 = INPUT;
    pub const ANCHOR_COUNT: usize = ANCHORS;

    /// Đọc tên tensor và cờ batch động (chiều batch −1) từ `io` của `entry`.
    /// Từ chối nếu `entry` không phải `dev_only` hoặc đặt `ship: true` (SPEC-M03 Q4).
    ///
    /// # Errors
    /// [`crate::runtime::AiError::Lock`] khi `entry` sai cờ `dev_only`/`ship` hoặc sai I/O 192².
    pub fn new(
        service: Arc<InferenceService>,
        entry: &LockEntry,
        priority: Priority,
        det_threshold: f32,
    ) -> Result<Self, FaceError> {
        if entry.ship || !entry.dev_only {
            return Err(AiError::Lock(format!(
                "{}: full-range detector is dev_only and must not ship in 1.0 (SPEC-M03 Q4)",
                entry.id
            ))
            .into());
        }
        let bad = || AiError::Lock(format!("{}: unexpected full-range io", entry.id));
        let io = entry.io.as_ref().ok_or_else(bad)?;
        let [input] = &io.inputs[..] else {
            return Err(bad().into());
        };
        let batch = match input.shape[..] {
            [-1, 192, 192, 3] => MAX_BATCH,
            [1, 192, 192, 3] => 1,
            _ => return Err(bad().into()),
        };
        let output = |last: i64| {
            let found = io
                .outputs
                .iter()
                .find(|t| t.shape.get(1..) == Some(&[2304, last]));
            found.map(|t| t.name.clone()).ok_or_else(bad)
        };
        Ok(Self {
            service,
            input: input.name.clone(),
            regressors: output(16)?,
            scores: output(1)?,
            batch,
            anchors: ssd_anchors_full_range(),
            priority,
            det_threshold,
        })
    }
}

fn output<'a>(outputs: &'a [TensorOwned], name: &str, len: usize) -> Result<&'a [f32], AiError> {
    outputs
        .iter()
        .find(|t| t.name == name && t.data.len() == len)
        .map(|t| &t.data[..])
        .ok_or_else(|| AiError::Runtime(format!("bad output {name}")))
}

impl FaceDetector for BlazeFaceFull {
    fn model_id(&self) -> &'static str {
        Self::MODEL_ID
    }

    fn input_size(&self) -> u32 {
        Self::INPUT_SIZE
    }

    #[allow(clippy::cast_possible_wrap, clippy::cast_precision_loss)] // ≤ MAX_BATCH; 192
    fn detect(
        &self,
        tiles: &[DetTile<'_>],
        cancel: &CancellationToken,
    ) -> Result<Vec<Detection>, FaceError> {
        let mut per_tile = Vec::with_capacity(tiles.len());
        for batch in tiles.chunks(self.batch) {
            let n = batch.len();
            let data: Vec<f32> = batch
                .iter()
                .flat_map(|t| t.rgb8)
                .map(|&v| (f32::from(v) - 127.5) / 127.5)
                .collect();
            let result = self.service.infer(InferRequest {
                model_id: Self::MODEL_ID,
                inputs: vec![TensorView {
                    name: &self.input,
                    shape: &[n as i64, 192, 192, 3],
                    data: &data,
                }],
                priority: self.priority,
                coalesce_key: None,
                cancel: cancel.clone(),
            })?;
            let reg = output(&result.outputs, &self.regressors, n * ANCHORS * COORDS)?;
            let scores = output(&result.outputs, &self.scores, n * ANCHORS)?;
            let rows = reg
                .chunks_exact(ANCHORS * COORDS)
                .zip(scores.chunks_exact(ANCHORS));
            per_tile.extend(batch.iter().zip(rows).map(|(tile, (reg, scores))| {
                decode_blazeface(reg, scores, &self.anchors, INPUT, self.det_threshold)
                    .iter()
                    .map(|d| multiscale::to_analysis(d, &tile.to_analysis, INPUT as f32))
                    .collect()
            }));
        }
        Ok(multiscale::drop_cut(per_tile, tiles, INPUT))
    }
}

fn render_tile(
    src: &dyn AnalysisSource,
    lb: &Letterbox,
    input: u32,
    cancel: &CancellationToken,
) -> Result<Vec<u8>, FaceError> {
    let [w, h] = lb.content;
    let pad = lb.pad.map(|n| n as usize);
    #[allow(clippy::cast_precision_loss)] // lề < cạnh đầu vào model
    let origin = lb.to_analysis.apply(PointN {
        x: lb.pad[0] as f32,
        y: lb.pad[1] as f32,
    });
    let mut m = lb.to_analysis;
    m.m[0][2] = origin.x;
    m.m[1][2] = origin.y;
    let rgb = src.sample_affine(&m, w, h, cancel)?;
    let (row, stride) = (w as usize * 3, input as usize * 3);
    if rgb.len() != row * h as usize {
        return Err(FaceError::Source("crop size mismatch".into()));
    }
    let mut out = vec![0; stride * input as usize];
    for (to, from) in out
        .chunks_exact_mut(stride)
        .skip(pad[1])
        .zip(rgb.chunks_exact(row))
    {
        to[pad[0] * 3..][..row].copy_from_slice(from);
    }
    Ok(out)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // ≤ COARSE_EDGE
fn coarse_size(space: &AnalysisSpace) -> [u32; 2] {
    let full = [space.width_px_full, space.height_px_full];
    let long = full[0].max(full[1]);
    let k = f64::from(COARSE_EDGE.min(long)) / f64::from(long);
    full.map(|n| ((f64::from(n) * k).round() as u32).max(1))
}

/// Chạy BlazeFace full-range chỉ với P1 (toàn khung 2048) + P2 (lưới ô 512 trên 2048), không P3,
/// để so sánh trực tiếp với P1+P2+P3 của BlazeFace short-range trên ảnh nhóm (SPEC-M03 Q4).
///
/// # Errors
/// [`FaceError::Cancelled`], lỗi nguồn ảnh hoặc lỗi suy luận.
pub fn detect_full_range_p1_p2(
    src: &dyn AnalysisSource,
    space: &AnalysisSpace,
    detector: &dyn FaceDetector,
    cancel: &CancellationToken,
) -> Result<Vec<Detection>, FaceError> {
    let input = detector.input_size();
    let pass = |rects: &[TileRect], side: u32, frame: [u32; 2]| {
        let mut pixels = Vec::with_capacity(rects.len());
        for rect in rects {
            let lb = letterbox(rect, side, frame, input);
            pixels.push((render_tile(src, &lb, input, cancel)?, lb.to_analysis));
        }
        let tiles: Vec<_> = rects
            .iter()
            .zip(&pixels)
            .map(|(r, (rgb8, to_analysis))| DetTile {
                rgb8,
                to_analysis: *to_analysis,
                touches_image_edge: [
                    r.x == 0,
                    r.y == 0,
                    r.x + r.w == frame[0],
                    r.y + r.h == frame[1],
                ],
            })
            .collect();
        detector.detect(&tiles, cancel)
    };

    let coarse = coarse_size(space);
    let [w, h] = coarse;
    let whole = TileRect { x: 0, y: 0, w, h };
    let mut found = pass(&[whole], w.max(h), coarse)?;
    found.extend(pass(&tile_grid(coarse), TILE, coarse)?);
    Ok(weighted_nms(found, NMS_IOU))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
mod tests {
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
        time::Instant,
    };

    use serde_json::json;
    use tempfile::TempDir;
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::{
        face::{
            Affine2, AnalysisImage, BlazeFaceShort, RectN, detect_multiscale,
            ssd_anchors_short_range,
        },
        provider::{HealthFile, ProviderPrefs, ProviderSelector},
        runtime::{
            AiError, BlocklistRule, InferenceBackend, ModelLock, Precision, Provider,
            ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
        },
        service::{Host, fallback::RuntimeChanged},
    };

    fn full_lock_entry(batch: i64, dev_only: bool, ship: bool) -> LockEntry {
        let tensor =
            |name: &str, shape: &[i64]| json!({"name": name, "shape": shape, "dtype": "f32"});
        let lock = json!({
            "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
                "id": "mediapipe-face-detector-full", "version": "0.1.0-eval", "task": "face_detection",
                "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-26"},
                "licenses": {}, "verdict": "YELLOW", "commercial": "conditional",
                "files": [{"name": "face_detector_full.fp32.onnx", "sha256": "0".repeat(64), "size": 1,
                           "format": "onnx", "precision": "fp32"}],
                "io": {"inputs": [tensor("input", &[batch, 192, 192, 3])],
                       "outputs": [tensor("regressors", &[batch, 2304, 16]),
                                   tensor("classificators", &[batch, 2304, 1])],
                       "canary": {"seed": 3003, "tol_max_abs": 0.1}},
                "requirements": {"providers": ["cpu"]},
                "notice_files": [], "ship": ship, "dev_only": dev_only,
            }],
        });
        ModelLock::parse(lock.to_string().as_bytes())
            .unwrap()
            .models
            .remove(0)
    }

    fn short_lock_entry(batch: i64) -> LockEntry {
        let tensor =
            |name: &str, shape: &[i64]| json!({"name": name, "shape": shape, "dtype": "f32"});
        let lock = json!({
            "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
                "id": "mediapipe-face-detector-short", "version": "1.0.0", "task": "face_detection",
                "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-26"},
                "licenses": {}, "verdict": "GREEN", "commercial": "yes",
                "files": [{"name": "face_detector_short.fp32.onnx", "sha256": "0".repeat(64), "size": 1,
                           "format": "onnx", "precision": "fp32"}],
                "io": {"inputs": [tensor("input", &[batch, 128, 128, 3])],
                       "outputs": [tensor("regressors", &[batch, 896, 16]),
                                   tensor("classificators", &[batch, 896, 1])],
                       "canary": {"seed": 3001, "tol_max_abs": 0.1}},
                "requirements": {"providers": ["cpu"]},
                "notice_files": [], "ship": false, "dev_only": false,
            }],
        });
        ModelLock::parse(lock.to_string().as_bytes())
            .unwrap()
            .models
            .remove(0)
    }

    struct MockWorld {
        dir: TempDir,
        /// Cạnh nhỏ nhất (px đầu vào model) mà model giả phát hiện được.
        min_px_short: usize,
        min_px_full: usize,
        short_tiles: Mutex<usize>,
        full_tiles: Mutex<usize>,
    }

    struct MockHost(Arc<MockWorld>);
    struct MockBackend(Arc<MockWorld>);
    struct MockSession {
        world: Arc<MockWorld>,
        is_full: bool,
        stats: SessionStats,
    }

    impl Host for MockHost {
        fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
            Ok(Box::new(MockBackend(Arc::clone(&self.0))))
        }
        fn selector(&self) -> ProviderSelector {
            let health = HealthFile::open(self.0.dir.path().join("ai-health.json"));
            ProviderSelector::new(Vec::new(), health)
        }
        fn resolve(&self, id: &str, _: Precision) -> Result<ResolvedModel, AiError> {
            let entry = if id == BlazeFaceFull::MODEL_ID {
                full_lock_entry(1, true, false)
            } else {
                short_lock_entry(1)
            };
            Ok(ResolvedModel {
                file: entry.files[0].clone(),
                entry: Arc::new(entry),
                path: PathBuf::new(),
            })
        }
        fn prefs(&self) -> ProviderPrefs {
            ProviderPrefs::default()
        }
        fn blocklist(&self) -> Vec<BlocklistRule> {
            Vec::new()
        }
        fn runtime_changed(&self, _: RuntimeChanged) {}
    }

    impl InferenceBackend for MockBackend {
        fn name(&self) -> &'static str {
            "mock-eval"
        }
        fn probe(&self) -> Result<Vec<Provider>, AiError> {
            Ok(vec![])
        }
        fn load(
            &self,
            model: &ResolvedModel,
            provider: &Provider,
            precision: Precision,
        ) -> Result<Box<dyn Session>, AiError> {
            let stats = SessionStats {
                provider: Some(provider.clone()),
                precision: Some(precision),
                ..SessionStats::default()
            };
            Ok(Box::new(MockSession {
                world: Arc::clone(&self.0),
                is_full: model.entry.id == BlazeFaceFull::MODEL_ID,
                stats,
            }))
        }
    }

    fn bright_blobs(image: &[f32], side: usize) -> Vec<[usize; 4]> {
        let mut todo: Vec<bool> = image.chunks_exact(3).map(|p| p[0] > 0.0).collect();
        let mut blobs = Vec::new();
        for start in 0..todo.len() {
            if !todo[start] {
                continue;
            }
            let mut b = [side, side, 0, 0];
            let mut stack = vec![start];
            todo[start] = false;
            while let Some(i) = stack.pop() {
                let (x, y) = (i % side, i / side);
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                let near = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < side).then(|| i + 1),
                    (y > 0).then(|| i - side),
                    (y + 1 < side).then(|| i + side),
                ];
                for j in near.into_iter().flatten() {
                    if std::mem::take(&mut todo[j]) {
                        stack.push(j);
                    }
                }
            }
            blobs.push(b);
        }
        blobs
    }

    impl Session for MockSession {
        fn run(
            &mut self,
            inputs: &[TensorView<'_>],
            _: &CancellationToken,
        ) -> Result<Vec<TensorOwned>, AiError> {
            let [input] = inputs else {
                panic!("one input");
            };
            let (side, n_anchors, min_px, anchors) = if self.is_full {
                (
                    192_usize,
                    BlazeFaceFull::ANCHOR_COUNT,
                    self.world.min_px_full,
                    ssd_anchors_full_range(),
                )
            } else {
                (
                    128_usize,
                    896_usize,
                    self.world.min_px_short,
                    ssd_anchors_short_range(),
                )
            };
            assert_eq!(input.shape[1..], [side as i64, side as i64, 3]);
            let n = input.shape[0] as usize;
            if self.is_full {
                *self.world.full_tiles.lock().unwrap() += n;
            } else {
                *self.world.short_tiles.lock().unwrap() += n;
            }

            let mut reg = vec![0.0_f32; n * n_anchors * 16];
            let mut scores = vec![-10.0_f32; n * n_anchors];
            for (t, image) in input.data.chunks_exact(side * side * 3).enumerate() {
                let blobs = bright_blobs(image, side);
                let seen = blobs
                    .iter()
                    .filter(|b| (b[2] - b[0]).min(b[3] - b[1]) >= min_px);
                for (row, b) in seen.enumerate() {
                    let [x0, y0, x1, y1] = b.map(|v| v as f32);
                    let (cx, cy) = (f32::midpoint(x0, x1), f32::midpoint(y0, y1));
                    let a = anchors[row];
                    let r = &mut reg[(t * n_anchors + row) * 16..][..16];
                    for xy in r.chunks_exact_mut(2) {
                        xy.copy_from_slice(&[cx - a.x * side as f32, cy - a.y * side as f32]);
                    }
                    r[2..4].copy_from_slice(&[x1 - x0, y1 - y0]);
                    scores[t * n_anchors + row] = 3.0;
                }
            }
            let tensor = |name: &str, last: i64, data| TensorOwned {
                name: name.to_owned(),
                shape: vec![n as i64, n_anchors as i64, last],
                data,
            };
            Ok(vec![
                tensor("classificators", 1, scores),
                tensor("regressors", 16, reg),
            ])
        }
        fn stats(&self) -> &SessionStats {
            &self.stats
        }
        fn input_specs(&self) -> &[TensorSpec] {
            &[]
        }
        fn output_specs(&self) -> &[TensorSpec] {
            &[]
        }
    }

    struct GroupScene {
        size: [u32; 2],
        /// `(bbox [x, y, w, h], iod_px)` trên ảnh gốc.
        faces: Vec<([f32; 4], f32)>,
    }

    impl GroupScene {
        fn space(&self) -> AnalysisSpace {
            AnalysisSpace {
                width_px_full: self.size[0],
                height_px_full: self.size[1],
                orientation: 1,
                lens_profile_hash: [0; 32],
            }
        }
        fn truth(&self) -> Vec<(RectN, f32)> {
            let [w, h] = self.size.map(|n| n as f32);
            self.faces
                .iter()
                .map(|(f, iod)| {
                    (
                        RectN {
                            x: f[0] / w,
                            y: f[1] / h,
                            w: f[2] / w,
                            h: f[3] / h,
                        },
                        *iod,
                    )
                })
                .collect()
        }
    }

    impl AnalysisSource for GroupScene {
        fn analysis_image(
            &self,
            _: u32,
            _: &CancellationToken,
        ) -> Result<AnalysisImage, FaceError> {
            Err(FaceError::Source("not needed".into()))
        }
        fn sample_affine(
            &self,
            m: &Affine2,
            out_w: u32,
            out_h: u32,
            _: &CancellationToken,
        ) -> Result<Vec<u8>, FaceError> {
            let out = [out_w, out_h];
            let cover = |f: &[f32; 4], i: usize| -> Vec<f32> {
                let size = self.size[i] as f32;
                let (step, start) = (m.m[i][i] * size, m.m[i][2] * size);
                (0..out[i])
                    .map(|p| {
                        let a = start + p as f32 * step;
                        ((a + step).min(f[i] + f[i + 2]) - a.max(f[i])).max(0.0) / step
                    })
                    .collect()
            };
            let mut light = vec![0.0_f32; (out_w * out_h) as usize];
            for (f, _) in &self.faces {
                let (cx, cy) = (cover(f, 0), cover(f, 1));
                for (row, y) in light.chunks_exact_mut(out_w as usize).zip(&cy) {
                    for (v, x) in row.iter_mut().zip(&cx) {
                        *v += x * y;
                    }
                }
            }
            let px = |v: f32| [(20.0 + 215.0 * v).round() as u8; 3];
            Ok(light.into_iter().flat_map(px).collect())
        }
    }

    fn iou(a: &RectN, b: &RectN) -> f32 {
        let iw = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
        let ih = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
        let inter = iw.max(0.0) * ih.max(0.0);
        inter / (a.w * a.h + b.w * b.h - inter)
    }

    /// 40 mặt trên ảnh 45MP (8256×5504): 24 mặt có IOD 20–40 px, 16 mặt có IOD 40–60 px.
    fn synthetic_group_45mp() -> GroupScene {
        let faces = (0..40_u16)
            .map(|i| {
                let (col, row) = (f32::from(i % 8), f32::from(i / 8));
                let iod = if i < 24 {
                    20.0 + 19.0 * f32::from(i) / 23.0
                } else {
                    40.0 + 20.0 * f32::from(i - 24) / 15.0
                };
                let w = 2.2 * iod;
                let jitter = f32::from(i * 37 % 97);
                (
                    [
                        300.0 + 980.0 * col + 3.0 * jitter,
                        400.0 + 990.0 * row + 2.0 * jitter,
                        w,
                        1.2 * w,
                    ],
                    iod,
                )
            })
            .collect();
        GroupScene {
            size: [8256, 5504],
            faces,
        }
    }

    fn recall_in_range(truth: &[(RectN, f32)], dets: &[Detection], lo: f32, hi: f32) -> f32 {
        let mut total = 0_u32;
        let mut hit = 0_u32;
        for (gt, iod) in truth {
            if *iod >= lo && *iod < hi {
                total += 1;
                if dets.iter().any(|d| iou(&d.bbox, gt) >= 0.5) {
                    hit += 1;
                }
            }
        }
        assert!(total > 0);
        hit as f32 / total as f32
    }

    // TC-GOLD-FACE-002: anchor full-range khớp tham số MediaPipe (48×48, stride 4, 2304 anchor).
    #[test]
    fn full_range_anchors_match_mediapipe_grid() {
        let anchors = ssd_anchors_full_range();
        assert_eq!(anchors.len(), 2304);
        assert!((anchors[0].x - 0.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[0].y - 0.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[47].x - 47.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[47].y - 0.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[48].x - 0.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[48].y - 1.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[2303].x - 47.5 / 48.0).abs() <= 1e-6);
        assert!((anchors[2303].y - 47.5 / 48.0).abs() <= 1e-6);
    }

    // TC-GOLD-FACE-002: entry lock full-range bắt buộc dev_only=true, ship=false và đúng I/O 192².
    #[test]
    fn full_range_enforces_dev_only_and_io_shape() {
        let world = Arc::new(MockWorld {
            dir: tempfile::tempdir().unwrap(),
            min_px_short: 5,
            min_px_full: 4,
            short_tiles: Mutex::new(0),
            full_tiles: Mutex::new(0),
        });
        let service = Arc::new(InferenceService::new(MockHost(world)).unwrap());

        assert!(
            BlazeFaceFull::new(
                Arc::clone(&service),
                &full_lock_entry(1, true, false),
                Priority::Interactive,
                0.5
            )
            .is_ok()
        );
        assert!(
            BlazeFaceFull::new(
                Arc::clone(&service),
                &full_lock_entry(-1, true, false),
                Priority::Interactive,
                0.5
            )
            .is_ok()
        );
        // Q4: cấm ship=true hoặc dev_only=false.
        assert!(matches!(
            BlazeFaceFull::new(
                Arc::clone(&service),
                &full_lock_entry(1, false, false),
                Priority::Interactive,
                0.5
            ),
            Err(FaceError::Ai(AiError::Lock(_)))
        ));
        assert!(matches!(
            BlazeFaceFull::new(
                Arc::clone(&service),
                &full_lock_entry(1, true, true),
                Priority::Interactive,
                0.5
            ),
            Err(FaceError::Ai(AiError::Lock(_)))
        ));
        // Sai shape (128 thay vì 192) bị từ chối.
        assert!(matches!(
            BlazeFaceFull::new(
                Arc::clone(&service),
                &short_lock_entry(1),
                Priority::Interactive,
                0.5
            ),
            Err(FaceError::Ai(AiError::Lock(_)))
        ));
    }

    // TC-GOLD-FACE-002: so sánh 2 phương án cho ảnh nhóm 45MP (IOD 20–40 px và ≥ 40 px):
    // (A) BlazeFaceShort 128² + P3 tiling (98 ô) vs (B) BlazeFaceFull 192² + P1+P2 (21 ô).
    #[test]
    fn compare_full_range_vs_p3_tiling_on_group_45mp() {
        let world = Arc::new(MockWorld {
            dir: tempfile::tempdir().unwrap(),
            // Ngưỡng kích thước mặt tối thiểu (px đầu vào): 5 px cho 128² (P3 cho 5,5 px ở IOD 20),
            // 4 px cho 192² (P2 cho 4,1 px ở IOD 20 trên 45MP).
            min_px_short: 5,
            min_px_full: 4,
            short_tiles: Mutex::new(0),
            full_tiles: Mutex::new(0),
        });
        let service = Arc::new(InferenceService::new(MockHost(Arc::clone(&world))).unwrap());
        let short_det = BlazeFaceShort::new(
            Arc::clone(&service),
            &short_lock_entry(1),
            Priority::Interactive,
            0.5,
        )
        .unwrap();
        let full_det = BlazeFaceFull::new(
            Arc::clone(&service),
            &full_lock_entry(1, true, false),
            Priority::Interactive,
            0.5,
        )
        .unwrap();

        let scene = synthetic_group_45mp();
        let truth = scene.truth();
        let cancel = CancellationToken::new();

        let t0 = Instant::now();
        let out_p3 = detect_multiscale(&scene, &scene.space(), &short_det, true, &cancel).unwrap();
        let ms_p3 = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let out_full = detect_full_range_p1_p2(&scene, &scene.space(), &full_det, &cancel).unwrap();
        let ms_full = t1.elapsed().as_secs_f64() * 1000.0;

        let tiles_p3 = *world.short_tiles.lock().unwrap();
        let tiles_full = *world.full_tiles.lock().unwrap();
        assert_eq!(tiles_p3, 1 + 20 + 77);
        assert_eq!(tiles_full, 1 + 20);

        let rec_p3_20_40 = recall_in_range(&truth, &out_p3, 20.0, 40.0);
        let rec_p3_ge40 = recall_in_range(&truth, &out_p3, 40.0, f32::INFINITY);
        let rec_full_20_40 = recall_in_range(&truth, &out_full, 20.0, 40.0);
        let rec_full_ge40 = recall_in_range(&truth, &out_full, 40.0, f32::INFINITY);

        assert!(rec_p3_20_40 >= 0.95, "P3 recall 20-40: {rec_p3_20_40}");
        assert!(rec_p3_ge40 >= 0.98, "P3 recall >=40: {rec_p3_ge40}");
        assert!(
            rec_full_20_40 >= 0.95,
            "Full recall 20-40: {rec_full_20_40}"
        );
        assert!(rec_full_ge40 >= 0.98, "Full recall >=40: {rec_full_ge40}");
        // Không trùng hộp (IoU > 0,3) ở cả hai phương án.
        for out in [&out_p3, &out_full] {
            for (i, a) in out.iter().enumerate() {
                assert!(out[..i].iter().all(|b| iou(&a.bbox, &b.bbox) <= 0.3));
            }
        }
        // Full-range P1+P2 xử lý ít tổng số pixel đầu vào hơn P3 tiling (~2,08× ít hơn).
        let px_p3 = tiles_p3 * 128 * 128;
        let px_full = tiles_full * 192 * 192;
        assert!(px_full < px_p3, "px_full={px_full} vs px_p3={px_p3}");
        let _ = (ms_p3, ms_full);
    }

    // TC-GOLD-FACE-002: batch động (-1) cho kết quả trùng từng bit với batch 1 trên BlazeFaceFull.
    #[test]
    fn full_range_dynamic_batch_matches_sequential() {
        let scene = synthetic_group_45mp();
        let cancel = CancellationToken::new();
        let run = |batch: i64| {
            let world = Arc::new(MockWorld {
                dir: tempfile::tempdir().unwrap(),
                min_px_short: 5,
                min_px_full: 4,
                short_tiles: Mutex::new(0),
                full_tiles: Mutex::new(0),
            });
            let service = Arc::new(InferenceService::new(MockHost(world)).unwrap());
            let det = BlazeFaceFull::new(
                service,
                &full_lock_entry(batch, true, false),
                Priority::Interactive,
                0.5,
            )
            .unwrap();
            detect_full_range_p1_p2(&scene, &scene.space(), &det, &cancel).unwrap()
        };
        assert!(run(-1) == run(1));
    }

    // TC-GOLD-FACE-002: cùng ngưỡng kích thước đầu vào (5 px) trên ảnh 45MP, P3 tiling giữ recall
    // 1,00 cho IOD 20–40 px nhờ mật độ pixel hiệu dụng cao hơn 1,33× (0,124 vs 0,093 px_in/px_full).
    #[test]
    fn equal_input_threshold_shows_p3_density_advantage_on_45mp() {
        let world = Arc::new(MockWorld {
            dir: tempfile::tempdir().unwrap(),
            min_px_short: 5,
            min_px_full: 5,
            short_tiles: Mutex::new(0),
            full_tiles: Mutex::new(0),
        });
        let service = Arc::new(InferenceService::new(MockHost(world)).unwrap());
        let short_det = BlazeFaceShort::new(
            Arc::clone(&service),
            &short_lock_entry(1),
            Priority::Interactive,
            0.5,
        )
        .unwrap();
        let full_det = BlazeFaceFull::new(
            service,
            &full_lock_entry(1, true, false),
            Priority::Interactive,
            0.5,
        )
        .unwrap();

        let scene = synthetic_group_45mp();
        let truth = scene.truth();
        let cancel = CancellationToken::new();
        let out_p3 = detect_multiscale(&scene, &scene.space(), &short_det, true, &cancel).unwrap();
        let out_full = detect_full_range_p1_p2(&scene, &scene.space(), &full_det, &cancel).unwrap();

        let rec_p3_20_40 = recall_in_range(&truth, &out_p3, 20.0, 40.0);
        let rec_full_20_40 = recall_in_range(&truth, &out_full, 20.0, 40.0);
        assert!(rec_p3_20_40 >= 0.95, "P3 recall 20-40: {rec_p3_20_40}");
        assert!(
            rec_full_20_40 < rec_p3_20_40,
            "expected full-range P2 ({rec_full_20_40}) < P3 ({rec_p3_20_40}) at equal 5px input threshold"
        );
    }
}
