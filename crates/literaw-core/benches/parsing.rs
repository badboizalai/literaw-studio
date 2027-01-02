//! SPEC-M04 T-M04-13 — Perf matrix (24/45/61MP × 1/4/8 faces), A04 preview/tile,
//! `MaskSet` zstd cache hit, and VRAM/GPU parity hooks.
//!
//! Covers:
//! - `TC-PERF-PARSE-001`: A03 stage breakdown + totals (24MP / 45MP / 61MP, 1 face, p95).
//! - `TC-PERF-PARSE-002`: Per-extra-face scaling (1 / 4 / 8 faces, ROI + polygon, p95).
//! - `TC-PERF-PARSE-003`: A04 `MaskRefine` preview (fit-screen) and export tile 1024² (CPU + GPU).
//! - `TC-PERF-PARSE-004`: `MaskSet` cache hit via `AiResultCache` (zstd decompress + decode, ≤ 10 ms;
//!   compressed size ≤ 4 MB).
//! - `TC-INT-AI-002`: DirectML vs CPU parity (skipped while `models.lock.json` keeps
//!   `providers: ["cpu"]` and `ship: false` for `mediapipe-selfie-multiclass-256`).
//!
//! Note on ONNX Runtime: `mediapipe-selfie-multiclass-256` is `ship: false` and not bundled in the
//! repository. A03 benchmarks use a deterministic synthetic `FaceParser` that returns a realistic
//! pre-computed `[256×256×6]` softmax map, measuring the full real A03 non-ONNX pipeline (stretch,
//! affine ROI sampling, bilinear warp-back, Chebyshev feather fusion, 478-landmark SDF polygon
//! raster, teeth heuristic, joint bilateral quarter-grid refinement, layer composition, Voronoi
//! face ownership, and confidence).

#![allow(
    clippy::expect_used,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names
)]

use std::{
    fs,
    future::Future,
    hint::black_box,
    path::PathBuf,
    sync::Arc,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use literaw_ai::{
    cache::AiResultCache,
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, Face, FaceError, FaceId,
        FaceQuality, FaceSet, FaceTimings, Keypoints6, LANDMARK_COUNT, Landmarks478, Point3N,
        PointN, Pose, RectN, regions as r,
    },
    parsing::{
        CLASS_BACKGROUND, CLASS_BODY_SKIN, CLASS_CLOTHES, CLASS_FACE_SKIN, CLASS_HAIR,
        CLASS_OTHERS, FaceParser, MULTICLASS_CLASSES, MULTICLASS_INPUT_SIZE,
        MULTICLASS_NUM_CLASSES, MaskClass, MaskSet, ParseError, ParseOptions, infer_multiclass,
        mask_dimensions, raster_face_parts,
    },
    runtime::{Precision, ProviderClass},
};
use literaw_core::{
    analysis::{
        mask_refine::MaskRefine,
        parsing::{PersonParsingPipeline, PersonParsingService, srgb8_image_to_oklab},
    },
    graph::{AiCachePort, NodeId, analysis_key, default_registry},
    mask::{
        coord::{CoordMap, RenderRegion},
        refine::joint_bilateral_quarter,
        stroke::GuideSource,
    },
    params::{DevelopParams, mask::MaskError, params_hash},
};
use literaw_gpu::nodes::mask_refine::MaskRefinePass;
use tokio_util::sync::CancellationToken;

const OBJ: &str = include_str!("../../../tools/gen-landmark-regions/data/canonical_face_model.obj");
const REPO_LOCK: &str = include_str!("../../../models/models.lock.json");

const THREADS: usize = 8;
const SIZES: [(&str, u32, u32); 3] = [
    ("24MP", 6000, 4000),
    ("45MP", 8192, 5464),
    ("61MP", 9568, 6376),
];

#[derive(Clone, Copy)]
struct Stats {
    p50_ms: f64,
    p95_ms: f64,
    min_ms: f64,
    max_ms: f64,
    samples: usize,
}

impl Stats {
    fn from_durations(mut d: Vec<Duration>) -> Self {
        d.sort_unstable();
        let n = d.len();
        let ms = |dur: Duration| dur.as_secs_f64() * 1e3;
        let idx = |pct: usize| ((n * pct).div_ceil(100)).saturating_sub(1).min(n - 1);
        Self {
            p50_ms: ms(d[idx(50)]),
            p95_ms: ms(d[idx(95)]),
            min_ms: ms(d[0]),
            max_ms: ms(d[n - 1]),
            samples: n,
        }
    }
}

fn measure<T>(warmup: usize, iters: usize, mut f: impl FnMut() -> T) -> (Stats, T) {
    for _ in 0..warmup {
        black_box(f());
    }
    let mut times = Vec::with_capacity(iters);
    let mut last = None;
    for _ in 0..iters {
        let t0 = Instant::now();
        let out = black_box(f());
        times.push(t0.elapsed());
        last = Some(out);
    }
    (
        Stats::from_durations(times),
        last.expect("at least one iteration"),
    )
}

fn env_iters(var: &str, default: usize) -> usize {
    std::env::var(var)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n >= 1)
        .unwrap_or(default)
}

fn canonical_landmarks_at(center: [f32; 2], height_norm: f32, roll_deg: f32) -> Landmarks478 {
    let [center_x, center_y] = center;
    let verts: Vec<[f32; 3]> = OBJ
        .lines()
        .filter_map(|l| l.strip_prefix("v "))
        .map(|l| {
            let mut n = l
                .split_whitespace()
                .map(|s| s.parse::<f32>().expect("obj float"));
            let x = n.next().expect("x");
            let y = -n.next().expect("y");
            let z = n.next().expect("z");
            [x, y, z]
        })
        .collect();
    assert_eq!(verts.len(), 468);

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for v in &verts {
        min_x = min_x.min(v[0]);
        max_x = max_x.max(v[0]);
        min_y = min_y.min(v[1]);
        max_y = max_y.max(v[1]);
    }
    let h_span = (max_y - min_y).max(1e-6);
    let vcx = 0.5 * (min_x + max_x);
    let vcy = 0.5 * (min_y + max_y);
    let scale = height_norm / h_span;
    let angle = -roll_deg.to_radians();
    let (sin, cos) = angle.sin_cos();

    let mut pts = vec![
        Point3N {
            x: center_x,
            y: center_y,
            z: 0.0,
        };
        LANDMARK_COUNT
    ];
    for (i, v) in verts.iter().enumerate() {
        let dx = (v[0] - vcx) * scale;
        let dy = (v[1] - vcy) * scale;
        pts[i] = Point3N {
            x: center_x + dx * cos - dy * sin,
            y: center_y + dx * sin + dy * cos,
            z: v[2] * scale,
        };
    }

    let avg_pts = |ids: &[u16], pts: &[Point3N]| -> Point3N {
        let n = ids.len() as f32;
        let (sx, sy, sz) = ids.iter().fold((0.0, 0.0, 0.0), |(ax, ay, az), &i| {
            let p = pts[usize::from(i)];
            (ax + p.x, ay + p.y, az + p.z)
        });
        Point3N {
            x: sx / n,
            y: sy / n,
            z: sz / n,
        }
    };
    let right_eye_c = avg_pts(r::EYE_RIGHT, &pts);
    let left_eye_c = avg_pts(r::EYE_LEFT, &pts);
    let iris_r = height_norm * 0.03;

    pts[usize::from(r::IRIS_RIGHT_CENTER)] = right_eye_c;
    pts[usize::from(r::IRIS_LEFT_CENTER)] = left_eye_c;
    let ring_offsets = [[iris_r, 0.0], [0.0, -iris_r], [-iris_r, 0.0], [0.0, iris_r]];
    for (&idx, [ox, oy]) in r::IRIS_RIGHT_RING.iter().zip(ring_offsets) {
        pts[usize::from(idx)] = Point3N {
            x: right_eye_c.x + ox,
            y: right_eye_c.y + oy,
            z: right_eye_c.z,
        };
    }
    for (&idx, [ox, oy]) in r::IRIS_LEFT_RING.iter().zip(ring_offsets) {
        pts[usize::from(idx)] = Point3N {
            x: left_eye_c.x + ox,
            y: left_eye_c.y + oy,
            z: left_eye_c.z,
        };
    }

    pts.into_boxed_slice()
        .try_into()
        .ok()
        .expect("478 landmarks")
}

fn make_face(id: u64, center: [f32; 2], height_norm: f32, space: &AnalysisSpace) -> Face {
    let lm = canonical_landmarks_at(center, height_norm, 0.0);
    let wf = space.width_px_full as f32;
    let hf = space.height_px_full as f32;
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
    for &idx in r::FACE_OVAL {
        let p = lm[usize::from(idx)];
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let il = lm[usize::from(r::IRIS_LEFT_CENTER)];
    let ir = lm[usize::from(r::IRIS_RIGHT_CENTER)];
    let iod_px = ((il.x - ir.x) * wf).hypot((il.y - ir.y) * hf);
    let width_px = (max_x - min_x) * wf;
    let height_px = (max_y - min_y) * hf;
    let pt = |i: u16| {
        let p = lm[usize::from(i)];
        PointN { x: p.x, y: p.y }
    };
    Face {
        face_id: FaceId(id),
        bbox: RectN {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        },
        score: 0.98,
        keypoints: Keypoints6([
            pt(r::IRIS_RIGHT_CENTER),
            pt(r::IRIS_LEFT_CENTER),
            pt(1),
            pt(13),
            pt(234),
            pt(454),
        ]),
        landmarks: Some(lm),
        presence: Some(0.97),
        pose: Pose {
            roll_deg: 0.0,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
        },
        iod_px,
        face_w_px: width_px,
        face_h_px: height_px,
        quality: FaceQuality::default(),
        roi_passes: 1,
    }
}

fn make_faceset(space: AnalysisSpace, count: usize) -> FaceSet {
    let faces = match count {
        1 => vec![make_face(1, [0.5, 0.42], 0.28, &space)],
        4 => [0.22, 0.41, 0.59, 0.78]
            .into_iter()
            .enumerate()
            .map(|(i, cx)| make_face(i as u64 + 1, [cx, 0.42], 0.20, &space))
            .collect(),
        8 => {
            let mut v = Vec::with_capacity(8);
            for row in 0..2 {
                let cy = if row == 0 { 0.30 } else { 0.65 };
                for (col, cx) in [0.18, 0.40, 0.60, 0.82].into_iter().enumerate() {
                    let id = (row * 4 + col) as u64 + 1;
                    v.push(make_face(id, [cx, cy], 0.16, &space));
                }
            }
            v
        }
        _ => unreachable!(),
    };
    FaceSet {
        faces,
        space,
        rejected_count: 0,
        models: vec!["mediapipe-face-landmarks-478@1.0.0".into()],
        precision: Precision::Fp32,
        provider_class: ProviderClass::Cpu,
        impl_version: 1,
        timings_ms: FaceTimings::default(),
    }
}

/// Synthetic portrait held at mask resolution (`4096 × H_m`) so `sample_affine` performs realistic
/// bilinear sampling for ROI crops, mask RGB8, and teeth patches.
struct SyntheticPortrait {
    w: u32,
    h: u32,
    rgb8: Vec<u8>,
    space: AnalysisSpace,
}

impl SyntheticPortrait {
    fn new(full_w: u32, full_h: u32) -> Self {
        let space = AnalysisSpace {
            width_px_full: full_w,
            height_px_full: full_h,
            orientation: 1,
            lens_profile_hash: [0u8; 32],
        };
        let (w, h) = mask_dimensions(&space, 4096);
        let mut rgb8 = vec![0u8; (w as usize) * (h as usize) * 3];
        let wf = w as f32;
        let hf = h as f32;
        for y in 0..h {
            let ny = (y as f32 + 0.5) / hf;
            let row = (y * w) as usize * 3;
            for x in 0..w {
                let nx = (x as f32 + 0.5) / wf;
                let dx = (nx - 0.5) / 0.14;
                let dy = (ny - 0.42) / 0.19;
                let in_face = dx * dx + dy * dy <= 1.0;
                let in_hair = {
                    let hx = (nx - 0.5) / 0.20;
                    let hy = (ny - 0.34) / 0.24;
                    hx * hx + hy * hy <= 1.0 && !in_face
                };
                let ripple = ((nx * 40.0).sin() * (ny * 40.0).cos() * 10.0) as i32;
                let [r, g, b] = if in_face {
                    [
                        (212 + ripple).clamp(0, 255) as u8,
                        (172 + ripple).clamp(0, 255) as u8,
                        (148 + ripple).clamp(0, 255) as u8,
                    ]
                } else if in_hair {
                    [
                        (38 + ripple).clamp(0, 255) as u8,
                        (32 + ripple).clamp(0, 255) as u8,
                        (28 + ripple).clamp(0, 255) as u8,
                    ]
                } else {
                    [
                        (96 + ripple).clamp(0, 255) as u8,
                        (112 + ripple).clamp(0, 255) as u8,
                        (126 + ripple).clamp(0, 255) as u8,
                    ]
                };
                let idx = row + (x as usize) * 3;
                rgb8[idx] = r;
                rgb8[idx + 1] = g;
                rgb8[idx + 2] = b;
            }
        }
        Self { w, h, rgb8, space }
    }

    fn make_analysis_image(&self, long_edge: u32) -> AnalysisImage {
        let (aw, ah) = mask_dimensions(&self.space, long_edge);
        let cancel = CancellationToken::new();
        let affine = Affine2 {
            m: [[1.0 / aw as f32, 0.0, 0.0], [0.0, 1.0 / ah as f32, 0.0]],
        };
        let rgb8 = self
            .sample_affine(&affine, aw, ah, &cancel)
            .expect("analysis image");
        AnalysisImage {
            w: aw,
            h: ah,
            rgb8,
            space: self.space,
            exposure_gain: 1.0,
            ctx_hash: [0x42; 32],
        }
    }
}

impl AnalysisSource for SyntheticPortrait {
    fn analysis_image(
        &self,
        long_edge: u32,
        _: &CancellationToken,
    ) -> Result<AnalysisImage, FaceError> {
        Ok(self.make_analysis_image(long_edge))
    }

    fn sample_affine(
        &self,
        affine: &Affine2,
        dst_w: u32,
        dst_h: u32,
        cancel: &CancellationToken,
    ) -> Result<Vec<u8>, FaceError> {
        if cancel.is_cancelled() {
            return Err(FaceError::Cancelled);
        }
        let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 3];
        let m = affine.m;
        let sw = self.w as f32;
        let sh = self.h as f32;
        let max_x = self.w - 1;
        let max_y = self.h - 1;
        for dy in 0..dst_h {
            let yf = dy as f32 + 0.5;
            let row = (dy * dst_w) as usize * 3;
            for dx in 0..dst_w {
                let xf = dx as f32 + 0.5;
                let u = m[0][0] * xf + m[0][1] * yf + m[0][2];
                let v = m[1][0] * xf + m[1][1] * yf + m[1][2];
                let sx = (u * sw - 0.5).clamp(0.0, max_x as f32);
                let sy = (v * sh - 0.5).clamp(0.0, max_y as f32);
                let x0 = sx.floor() as u32;
                let y0 = sy.floor() as u32;
                let x1 = (x0 + 1).min(max_x);
                let y1 = (y0 + 1).min(max_y);
                let fx = sx - x0 as f32;
                let fy = sy - y0 as f32;
                let wx0 = 1.0 - fx;
                let wy0 = 1.0 - fy;
                let i00 = ((y0 * self.w + x0) as usize) * 3;
                let i10 = ((y0 * self.w + x1) as usize) * 3;
                let i01 = ((y1 * self.w + x0) as usize) * 3;
                let i11 = ((y1 * self.w + x1) as usize) * 3;
                let dst = row + (dx as usize) * 3;
                for c in 0..3 {
                    let top =
                        f32::from(self.rgb8[i00 + c]) * wx0 + f32::from(self.rgb8[i10 + c]) * fx;
                    let bot =
                        f32::from(self.rgb8[i01 + c]) * wx0 + f32::from(self.rgb8[i11 + c]) * fx;
                    out[dst + c] = (top * wy0 + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        Ok(out)
    }
}

/// Deterministic zero-ORT `FaceParser` returning a realistic pre-computed `[256×256×6]` softmax
/// portrait probability map (Σ_c = 1.0).
struct SyntheticMulticlass {
    probs: Vec<f32>,
}

impl SyntheticMulticlass {
    fn new() -> Self {
        let s = MULTICLASS_INPUT_SIZE as usize;
        let mut probs = vec![0.0f32; s * s * MULTICLASS_NUM_CLASSES];
        let sf = s as f32;
        for y in 0..s {
            let ny = (y as f32 + 0.5) / sf;
            for x in 0..s {
                let nx = (x as f32 + 0.5) / sf;
                let d_face = ((nx - 0.5) / 0.16).hypot((ny - 0.42) / 0.21);
                let d_hair = ((nx - 0.5) / 0.23).hypot((ny - 0.34) / 0.26);
                let d_body = ((nx - 0.5) / 0.22).hypot((ny - 0.72) / 0.22);
                let d_clothes = ((nx - 0.5) / 0.38).hypot((ny - 0.90) / 0.25);

                let p_face = (1.0 - d_face).clamp(0.0, 1.0);
                let p_hair = ((1.0 - d_hair).clamp(0.0, 1.0) * (1.0 - p_face)).max(0.0);
                let p_body = ((1.0 - d_body).clamp(0.0, 1.0) * (1.0 - p_face)).max(0.0);
                let p_clothes =
                    ((1.0 - d_clothes).clamp(0.0, 1.0) * (1.0 - p_body - p_face).max(0.0)).max(0.0);
                let p_others = 0.02;
                let p_bg = (1.0 - p_face - p_hair - p_body - p_clothes - p_others).max(0.05);
                let sum = p_bg + p_hair + p_body + p_face + p_clothes + p_others;
                let base = (y * s + x) * MULTICLASS_NUM_CLASSES;
                probs[base + CLASS_BACKGROUND] = p_bg / sum;
                probs[base + CLASS_HAIR] = p_hair / sum;
                probs[base + CLASS_BODY_SKIN] = p_body / sum;
                probs[base + CLASS_FACE_SKIN] = p_face / sum;
                probs[base + CLASS_CLOTHES] = p_clothes / sum;
                probs[base + CLASS_OTHERS] = p_others / sum;
            }
        }
        Self { probs }
    }
}

impl FaceParser for SyntheticMulticlass {
    fn model_id(&self) -> &'static str {
        "synthetic-multiclass"
    }

    fn classes(&self) -> &'static [&'static str] {
        &MULTICLASS_CLASSES
    }

    fn infer(&self, _rgb_256: &[u8], cancel: &CancellationToken) -> Result<Vec<f32>, ParseError> {
        if cancel.is_cancelled() {
            return Err(ParseError::Cancelled);
        }
        Ok(self.probs.clone())
    }
}

struct IdentityGrid([u32; 2]);

impl CoordMap for IdentityGrid {
    fn s_to_o(&self, level: u8, [x, y]: [f32; 2]) -> [f32; 2] {
        let scale = 2f32.powi(i32::from(level));
        [x * scale / self.0[0] as f32, y * scale / self.0[1] as f32]
    }

    fn o_pixel_size(&self) -> [u32; 2] {
        self.0
    }
}

impl GuideSource for IdentityGrid {
    fn oklab(&self, r: RenderRegion) -> Result<Vec<[f32; 3]>, MaskError> {
        Ok((r.y..r.y + r.h)
            .flat_map(|y| {
                (r.x..r.x + r.w).map(move |x| {
                    let s = ((x as f32) * 0.013).sin() * ((y as f32) * 0.017).cos();
                    [0.6 + 0.2 * s, 0.04 * s, 0.05 - 0.03 * s]
                })
            })
            .collect())
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        std::thread::yield_now();
    }
}

fn try_gpu() -> Option<(wgpu::AdapterInfo, wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter =
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let info = adapter.get_info();
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .ok()?;
    Some((info, device, queue))
}

fn dir_size_bytes(path: &PathBuf) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

#[allow(clippy::too_many_lines)]
fn main() {
    let a03_iters = env_iters("LITERAW_PARSING_A03_ITERS", 5);
    let a04_iters = env_iters("LITERAW_PARSING_A04_ITERS", 15);
    let cache_iters = env_iters("LITERAW_PARSING_CACHE_ITERS", 30);

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(THREADS)
        .build()
        .expect("rayon pool");
    let cancel = CancellationToken::new();
    let parser = Arc::new(SyntheticMulticlass::new());
    let pipeline = PersonParsingPipeline::new(
        Some((
            Arc::clone(&parser) as Arc<dyn FaceParser>,
            "synthetic-multiclass@1".into(),
        )),
        None,
    );

    println!(
        "=== SPEC-M04 T-M04-13 Parsing Benchmark (threads={THREADS}, a03_iters={a03_iters}, a04_iters={a04_iters}, cache_iters={cache_iters}) ==="
    );

    // -------------------------------------------------------------------------
    // TC-PERF-PARSE-001: A03 stage breakdown + totals (24MP / 45MP / 61MP, 1 face)
    // -------------------------------------------------------------------------
    let portrait_24 = SyntheticPortrait::new(6000, 4000);
    let img_24 = portrait_24.make_analysis_image(2048);
    let faces_24_1 = make_faceset(portrait_24.space, 1);
    let opts = ParseOptions::default();

    // Sub-stage 1: fuse + upsample probabilities + polygon raster (24MP, 1 face)
    let (fuse_poly_stats, _) = measure(1, a03_iters, || {
        pool.install(|| {
            let pass = infer_multiclass(
                parser.as_ref(),
                &portrait_24,
                &img_24,
                &faces_24_1,
                &opts,
                &cancel,
            )
            .expect("infer_multiclass");
            let fused = pass
                .fuse_planar(portrait_24.w, portrait_24.h, 0.25, &cancel)
                .expect("fuse_planar");
            let lm = faces_24_1.faces[0].landmarks.as_deref().expect("landmarks");
            let poly = raster_face_parts(lm, &portrait_24.space, 0.97).expect("raster_face_parts");
            (fused.len(), poly.len())
        })
    });
    println!(
        "TC-PERF-PARSE-001 stage_fuse_and_polygon_24mp_1f: p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={}) [budget CPU <= 400ms]",
        fuse_poly_stats.p50_ms,
        fuse_poly_stats.p95_ms,
        fuse_poly_stats.min_ms,
        fuse_poly_stats.max_ms,
        fuse_poly_stats.samples
    );

    // Sub-stage 2: joint bilateral quarter-grid @ 4096×2731 (5 planes, r=32/24)
    let guide_24 = srgb8_image_to_oklab(&portrait_24.rgb8);
    let fused_once = infer_multiclass(
        parser.as_ref(),
        &portrait_24,
        &img_24,
        &faces_24_1,
        &opts,
        &cancel,
    )
    .expect("infer_multiclass once")
    .fuse_planar(portrait_24.w, portrait_24.h, 0.25, &cancel)
    .expect("fuse_planar once");
    let radii = [32.0f32, 32.0, 32.0, 32.0, 24.0];
    let (jb_stats, _) = measure(1, a03_iters, || {
        let mut planes = [
            fused_once[CLASS_FACE_SKIN].clone(),
            fused_once[CLASS_BODY_SKIN].clone(),
            fused_once[CLASS_CLOTHES].clone(),
            fused_once[CLASS_OTHERS].clone(),
            fused_once[CLASS_HAIR].clone(),
        ];
        pool.install(|| {
            let mut slice_refs: Vec<(&mut [f32], f32)> = planes
                .iter_mut()
                .map(Vec::as_mut_slice)
                .zip(radii)
                .collect();
            joint_bilateral_quarter(
                &mut slice_refs,
                black_box(&guide_24),
                portrait_24.w,
                portrait_24.h,
            );
        });
        planes[0][0]
    });
    println!(
        "TC-PERF-PARSE-001 stage_jb_4096_5planes: p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={}) [budget CPU <= 900ms]",
        jb_stats.p50_ms, jb_stats.p95_ms, jb_stats.min_ms, jb_stats.max_ms, jb_stats.samples
    );

    // Total A03 (non-ORT pipeline) across 24MP / 45MP / 61MP (1 face)
    let mut maskset_24: Option<MaskSet> = None;
    let mut maskset_61: Option<MaskSet> = None;
    let mut a03_24_1f_p95 = 0.0;
    for (label, fw, fh) in SIZES {
        let portrait = SyntheticPortrait::new(fw, fh);
        let img = portrait.make_analysis_image(2048);
        let faces = make_faceset(portrait.space, 1);
        let (st, ms) = measure(1, a03_iters, || {
            pool.install(|| {
                pipeline
                    .parse(&portrait, &img, &faces, &opts, &cancel)
                    .expect("A03 parse")
            })
        });
        let budget = match label {
            "24MP" => 1600.0,
            "45MP" => 1800.0,
            _ => 2000.0,
        };
        println!(
            "TC-PERF-PARSE-001 a03_total_{label}_1f (synthetic parser, excl. ORT): p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={}) [budget CPU <= {budget:.0}ms incl. ORT]",
            st.p50_ms, st.p95_ms, st.min_ms, st.max_ms, st.samples
        );
        if label == "24MP" {
            a03_24_1f_p95 = st.p95_ms;
            maskset_24 = Some(ms);
        } else if label == "61MP" {
            maskset_61 = Some(ms);
        }
    }

    // -------------------------------------------------------------------------
    // TC-PERF-PARSE-002: Per-extra-face scaling (1 / 4 / 8 faces on 24MP)
    // -------------------------------------------------------------------------
    for n_faces in [4usize, 8] {
        let faces = make_faceset(portrait_24.space, n_faces);
        let (st, _) = measure(1, a03_iters, || {
            pool.install(|| {
                pipeline
                    .parse(&portrait_24, &img_24, &faces, &opts, &cancel)
                    .expect("A03 multi-face")
            })
        });
        let per_extra = (st.p95_ms - a03_24_1f_p95) / (n_faces - 1) as f64;
        println!(
            "TC-PERF-PARSE-002 a03_24mp_{n_faces}f: p50={:.2}ms p95={:.2}ms (delta/extra_face={:+.2}ms, n={}) [budget CPU <= +150ms/face incl. ORT]",
            st.p50_ms, st.p95_ms, per_extra, st.samples
        );
    }

    // -------------------------------------------------------------------------
    // TC-PERF-PARSE-003: A04 MaskRefine preview (fit-screen) & export tile 1024²
    // -------------------------------------------------------------------------
    let ms_24 = maskset_24.expect("24MP maskset");
    let ms_61 = maskset_61.expect("61MP maskset");

    let grid_24 = IdentityGrid([6000, 4000]);
    let refine_24 = MaskRefine::new(&grid_24, [6000, 4000], &grid_24);
    let preview_24 = RenderRegion {
        level: 2,
        x: 0,
        y: 0,
        w: 1500,
        h: 1000,
    };
    let tile_24 = RenderRegion {
        level: 0,
        x: 2048,
        y: 1024,
        w: 1024,
        h: 1024,
    };

    let grid_61 = IdentityGrid([9568, 6376]);
    let refine_61 = MaskRefine::new(&grid_61, [9568, 6376], &grid_61);
    let preview_61 = RenderRegion {
        level: 3,
        x: 0,
        y: 0,
        w: 1196,
        h: 797,
    };
    let tile_61 = RenderRegion {
        level: 0,
        x: 4096,
        y: 2048,
        w: 1024,
        h: 1024,
    };

    for (name, refine, ms, region, budget) in [
        (
            "preview_24mp_L2_1500x1000",
            &refine_24,
            &ms_24,
            preview_24,
            30.0,
        ),
        (
            "preview_61mp_L3_1196x797",
            &refine_61,
            &ms_61,
            preview_61,
            30.0,
        ),
        (
            "export_tile_24mp_1024x1024",
            &refine_24,
            &ms_24,
            tile_24,
            40.0,
        ),
        (
            "export_tile_61mp_1024x1024",
            &refine_61,
            &ms_61,
            tile_61,
            40.0,
        ),
    ] {
        let (st, _) = measure(2, a04_iters, || {
            pool.install(|| {
                refine
                    .mask_at(ms, MaskClass::FaceSkin, None, region, &cancel)
                    .expect("A04 CPU")
            })
        });
        println!(
            "TC-PERF-PARSE-003 a04_cpu_{name}: p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={}) [budget CPU <= {budget:.0}ms]",
            st.p50_ms, st.p95_ms, st.min_ms, st.max_ms, st.samples
        );
    }

    if let Some((info, device, queue)) = try_gpu() {
        let pass = MaskRefinePass::new(&device);
        println!(
            "TC-PERF-PARSE-003 gpu_adapter: name={:?} type={:?} backend={:?}",
            info.name, info.device_type, info.backend
        );
        for (name, refine, ms, region) in [
            ("preview_24mp_L2_1500x1000", &refine_24, &ms_24, preview_24),
            ("export_tile_24mp_1024x1024", &refine_24, &ms_24, tile_24),
            ("export_tile_61mp_1024x1024", &refine_61, &ms_61, tile_61),
        ] {
            let tile = refine
                .prepare_tile(ms, MaskClass::FaceSkin, None, region, &cancel)
                .expect("prepare_tile")
                .expect("plane exists");
            let (st, _) = measure(2, a04_iters, || {
                let mut encoder =
                    device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                let tex = pass
                    .encode(&device, &mut encoder, tile.gpu_input())
                    .expect("A04 GPU encode");
                queue.submit([encoder.finish()]);
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("device poll");
                tex.width()
            });
            println!(
                "TC-PERF-PARSE-003 a04_gpu_{name} ({:?}): p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={})",
                info.device_type, st.p50_ms, st.p95_ms, st.min_ms, st.max_ms, st.samples
            );
        }
    } else {
        println!("SKIP TC-PERF-PARSE-003 GPU: no wgpu adapter available");
    }

    // -------------------------------------------------------------------------
    // TC-PERF-PARSE-004: Cache hit MaskSet (AiResultCache zstd + from_bytes <= 10 ms)
    // -------------------------------------------------------------------------
    let cache_dir =
        std::env::temp_dir().join(format!("literaw-bench-m04-13-{}", std::process::id()));
    let _ = fs::remove_dir_all(&cache_dir);
    let blob_dir = cache_dir.join("cache");
    let cache = AiResultCache::open(&blob_dir, cache_dir.join("index.db"), 64 * 1024 * 1024)
        .expect("AiResultCache");
    let a03 = default_registry().get(NodeId("A03")).expect("A03 node");
    let params = DevelopParams::default();
    let key = analysis_key(
        a03,
        &params_hash(&params, a03.sections),
        &img_24.ctx_hash,
        &["synthetic-multiclass@1"],
    );
    let raw_bytes = ms_24.to_bytes();
    cache.put(key, &raw_bytes);
    let disk_bytes = dir_size_bytes(&blob_dir);

    let (cache_stats, decoded) = measure(3, cache_iters, || {
        let bytes = cache.get(&key).expect("cache hit");
        MaskSet::from_bytes(&bytes).expect("LRMK decode")
    });
    assert_eq!(decoded.mask_w, ms_24.mask_w);
    println!(
        "TC-PERF-PARSE-004 cache_hit_24mp_1f: p50={:.2}ms p95={:.2}ms (min={:.2} max={:.2}, n={}) [budget <= 10ms] | raw={:.2}MB disk_zstd={:.2}MB [budget <= 4MB]",
        cache_stats.p50_ms,
        cache_stats.p95_ms,
        cache_stats.min_ms,
        cache_stats.max_ms,
        cache_stats.samples,
        raw_bytes.len() as f64 / (1024.0 * 1024.0),
        disk_bytes as f64 / (1024.0 * 1024.0)
    );
    drop(cache);
    let _ = fs::remove_dir_all(&cache_dir);

    // -------------------------------------------------------------------------
    // TC-INT-AI-002: DirectML vs CPU parity gate check
    // -------------------------------------------------------------------------
    let lock_has_dml = serde_json::from_str::<serde_json::Value>(REPO_LOCK)
        .ok()
        .and_then(|v| {
            v.get("models")?
                .as_array()?
                .iter()
                .find(|m| {
                    m.get("id").and_then(|x| x.as_str()) == Some("mediapipe-selfie-multiclass-256")
                })
                .and_then(|m| m.pointer("/requirements/providers")?.as_array())
                .map(|arr| arr.iter().any(|p| p.as_str() == Some("directml")))
        })
        .unwrap_or(false);
    if lock_has_dml {
        println!(
            "TC-INT-AI-002: DirectML enabled in lock; run DirectML vs CPU parity on Windows hardware."
        );
    } else {
        println!(
            "SKIP TC-INT-AI-002: mediapipe-selfie-multiclass-256 has providers=[\"cpu\"] and ship=false in models/models.lock.json (DirectML not enabled)."
        );
    }
}
