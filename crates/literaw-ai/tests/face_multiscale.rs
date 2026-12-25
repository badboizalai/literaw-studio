//! SPEC-M03 T-M03-05 — phát hiện đa tỉ lệ P1/P2/P3, ghép tile, batch, hủy (TC-UNIT-FACE-003,
//! TC-INT-FACE-003). Model là session giả: tìm ô sáng trong đúng tensor detector nhận được rồi
//! trả `regressors`/`classificators` như BlazeFace; không có ảnh mặt người thật.
#![allow(clippy::unwrap_used)]
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)] // tọa độ pixel nhỏ, không âm

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use literaw_ai::{
    face::{
        Affine2, AnalysisImage, AnalysisSource, AnalysisSpace, BlazeFaceShort, Detection,
        FaceDetector, FaceError, PointN, RectN, TileRect, detect_multiscale, letterbox,
        ssd_anchors_short_range, tile_grid,
    },
    provider::{HealthFile, ProviderPrefs, ProviderSelector},
    runtime::{
        AiError, BlocklistRule, InferenceBackend, LockEntry, ModelLock, Precision, Provider,
        ResolvedModel, Session, SessionStats, TensorOwned, TensorSpec, TensorView,
    },
    service::{Host, InferenceService, Priority, fallback::RuntimeChanged},
};
use literaw_core::{
    analysis::PyramidSource,
    geom::{CropRect, GeomMap, Orientation, frames::Homography},
    pyramid::{LinearImage, PreviewPyramid},
};
use proptest::prelude::*;
use serde_json::json;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const INPUT: usize = 128;

// ───────────── Model giả ─────────────

struct World {
    dir: TempDir,
    /// Cạnh ô sáng nhỏ nhất (px đầu vào 128²) mà model giả "thấy".
    min_px: usize,
    run_time: Duration,
    installed: bool,
    /// Cỡ batch của từng lần chạy.
    runs: Mutex<Vec<usize>>,
}

struct FakeHost(Arc<World>);
struct FakeBackend(Arc<World>);
struct FakeSession(Arc<World>, SessionStats);

fn lock_entry(batch: i64) -> LockEntry {
    let tensor = |name: &str, shape: &[i64]| json!({"name": name, "shape": shape, "dtype": "f32"});
    let lock = json!({
        "schema_version": 2, "lock_seq": 1, "generated_by": "test", "models": [{
            "id": "mediapipe-face-detector-short", "version": "1.0.0", "task": "face_detection",
            "source": {"url": "https://example.invalid", "retrieved_on": "2026-12-24"},
            "licenses": {}, "verdict": "GREEN", "commercial": "yes",
            "files": [{"name": "m.onnx", "sha256": "0".repeat(64), "size": 1,
                       "format": "onnx", "precision": "fp32"}],
            "io": {"inputs": [tensor("input", &[batch, 128, 128, 3])],
                   "outputs": [tensor("regressors", &[batch, 896, 16]),
                               tensor("classificators", &[batch, 896, 1])],
                   "canary": {"seed": 1, "tol_max_abs": 0.01}},
            "requirements": {"providers": ["cpu"]},
            "notice_files": [], "ship": false, "dev_only": false,
        }],
    });
    ModelLock::parse(lock.to_string().as_bytes())
        .unwrap()
        .models
        .remove(0)
}

impl Host for FakeHost {
    fn backend(&self) -> Result<Box<dyn InferenceBackend>, AiError> {
        Ok(Box::new(FakeBackend(Arc::clone(&self.0))))
    }
    fn selector(&self) -> ProviderSelector {
        let health = HealthFile::open(self.0.dir.path().join("ai-health.json"));
        ProviderSelector::new(Vec::new(), health)
    }
    fn resolve(&self, id: &str, _: Precision) -> Result<ResolvedModel, AiError> {
        if !self.0.installed {
            return Err(AiError::ModelRequired {
                model_id: id.to_owned(),
                size_bytes: 1,
            });
        }
        let entry = lock_entry(1);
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

impl InferenceBackend for FakeBackend {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn probe(&self) -> Result<Vec<Provider>, AiError> {
        Ok(vec![])
    }
    fn load(
        &self,
        _: &ResolvedModel,
        provider: &Provider,
        precision: Precision,
    ) -> Result<Box<dyn Session>, AiError> {
        let stats = SessionStats {
            provider: Some(provider.clone()),
            precision: Some(precision),
            ..SessionStats::default()
        };
        Ok(Box::new(FakeSession(Arc::clone(&self.0), stats)))
    }
}

/// Hộp bao `[x0, y0, x1, y1]` của mỗi vùng sáng liên thông trong một ảnh NHWC 128².
fn bright_blobs(image: &[f32]) -> Vec<[usize; 4]> {
    let mut todo: Vec<bool> = image.chunks_exact(3).map(|p| p[0] > 0.0).collect();
    let mut blobs = Vec::new();
    for start in 0..todo.len() {
        if !todo[start] {
            continue;
        }
        let mut b = [INPUT, INPUT, 0, 0];
        let mut stack = vec![start];
        todo[start] = false;
        while let Some(i) = stack.pop() {
            let (x, y) = (i % INPUT, i / INPUT);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < INPUT).then(|| i + 1),
                (y > 0).then(|| i - INPUT),
                (y + 1 < INPUT).then(|| i + INPUT),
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

impl Session for FakeSession {
    fn run(
        &mut self,
        inputs: &[TensorView<'_>],
        _: &CancellationToken,
    ) -> Result<Vec<TensorOwned>, AiError> {
        let [input] = inputs else {
            panic!("one input");
        };
        assert_eq!(input.name, "input");
        assert_eq!(input.shape[1..], [128, 128, 3]);
        let n = input.shape[0] as usize;
        self.0.runs.lock().unwrap().push(n);
        // Như ONNX Runtime: lần chạy đã bắt đầu thì không nhìn `cancel`.
        thread::sleep(self.0.run_time);

        let anchors = ssd_anchors_short_range();
        let mut reg = vec![0.0; n * 896 * 16];
        let mut scores = vec![-10.0; n * 896];
        for (t, image) in input.data.chunks_exact(INPUT * INPUT * 3).enumerate() {
            let blobs = bright_blobs(image);
            let seen = blobs
                .iter()
                .filter(|b| (b[2] - b[0]).min(b[3] - b[1]) >= self.0.min_px);
            for (row, b) in seen.enumerate() {
                let [x0, y0, x1, y1] = b.map(|v| v as f32);
                let (cx, cy) = (f32::midpoint(x0, x1), f32::midpoint(y0, y1));
                let a = anchors[row];
                let r = &mut reg[(t * 896 + row) * 16..][..16];
                for xy in r.chunks_exact_mut(2) {
                    xy.copy_from_slice(&[cx - a.x * 128.0, cy - a.y * 128.0]);
                }
                r[2..4].copy_from_slice(&[x1 - x0, y1 - y0]);
                scores[t * 896 + row] = 3.0;
            }
        }
        let tensor = |name: &str, last: i64, data| TensorOwned {
            name: name.to_owned(),
            shape: vec![n as i64, 896, last],
            data,
        };
        Ok(vec![
            tensor("classificators", 1, scores),
            tensor("regressors", 16, reg),
        ])
    }
    fn stats(&self) -> &SessionStats {
        &self.1
    }
    fn input_specs(&self) -> &[TensorSpec] {
        &[]
    }
    fn output_specs(&self) -> &[TensorSpec] {
        &[]
    }
}

struct Rig {
    world: Arc<World>,
    detector: BlazeFaceShort,
}

fn rig_with(world: World, batch: i64) -> Rig {
    let world = Arc::new(world);
    let service = Arc::new(InferenceService::new(FakeHost(Arc::clone(&world))).unwrap());
    let entry = lock_entry(batch);
    let detector = BlazeFaceShort::new(service, &entry, Priority::Interactive, 0.5).unwrap();
    Rig { world, detector }
}

fn world(min_px: usize) -> World {
    World {
        dir: tempfile::tempdir().unwrap(),
        min_px,
        run_time: Duration::ZERO,
        installed: true,
        runs: Mutex::default(),
    }
}

fn rig(min_px: usize) -> Rig {
    rig_with(world(min_px), 1)
}

impl Rig {
    fn detect(&self, scene: &Scene, group: bool) -> Vec<Detection> {
        let cancel = CancellationToken::new();
        detect_multiscale(scene, &scene.space(), &self.detector, group, &cancel).unwrap()
    }
    fn runs(&self) -> Vec<usize> {
        std::mem::take(&mut self.world.runs.lock().unwrap())
    }
}

// ───────────── Cảnh tổng hợp ─────────────

/// "Mặt" là hình chữ nhật sáng `[x, y, w, h]` (px ảnh gốc) trên nền tối; lấy mẫu bằng tỉ lệ phủ
/// đúng của pixel đầu ra.
struct Scene {
    size: [u32; 2],
    faces: Vec<[f32; 4]>,
}

impl Scene {
    fn space(&self) -> AnalysisSpace {
        AnalysisSpace {
            width_px_full: self.size[0],
            height_px_full: self.size[1],
            orientation: 1,
            lens_profile_hash: [0; 32],
        }
    }
    fn truth(&self) -> Vec<RectN> {
        let [w, h] = self.size.map(|n| n as f32);
        let norm = |f: &[f32; 4]| RectN {
            x: f[0] / w,
            y: f[1] / h,
            w: f[2] / w,
            h: f[3] / h,
        };
        self.faces.iter().map(norm).collect()
    }
}

impl AnalysisSource for Scene {
    fn analysis_image(&self, _: u32, _: &CancellationToken) -> Result<AnalysisImage, FaceError> {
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
        // Tỉ lệ phủ của mặt trên từng pixel, theo một trục.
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
        for f in &self.faces {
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

// ───────────── Lưới tile + letterbox ─────────────

// TC-UNIT-FACE-003
#[test]
fn grid_of_common_photos() {
    // (rộng, cao, số ô); 2048×1365 cần 4 hàng: 3 hàng bước 384 bỏ sót 85 px đáy.
    for (w, h, want) in [
        (2048, 1365, 20),
        (4096, 2731, 77),
        (512, 512, 1),
        (400, 300, 1),
        (513, 512, 2),
        (2048, 400, 5),
    ] {
        assert_eq!(tile_grid([w, h]).len(), want, "{w}×{h}");
    }
    let whole = TileRect {
        x: 0,
        y: 0,
        w: 400,
        h: 300,
    };
    assert_eq!(tile_grid([400, 300]), [whole]);
}

proptest! {
    // TC-UNIT-FACE-003: lưới phủ kín khung, ô kề chồng ≥ 25%, không ô nào ra ngoài khung.
    #[test]
    fn grid_covers_frame_with_overlap(w in 1_u32..4096, h in 1_u32..4096) {
        let tiles = tile_grid([w, h]);
        prop_assert!(tiles.iter().all(|t| t.x + t.w <= w && t.y + t.h <= h));
        prop_assert!(tiles.iter().all(|t| t.w == w.min(512) && t.h == h.min(512)));
        let mut xs: Vec<u32> = tiles.iter().map(|t| t.x).collect();
        let mut ys: Vec<u32> = tiles.iter().map(|t| t.y).collect();
        for (v, len) in [(&mut xs, w), (&mut ys, h)] {
            v.sort_unstable();
            v.dedup();
            prop_assert_eq!(v[0], 0);
            prop_assert_eq!(v[v.len() - 1] + len.min(512), len);
            prop_assert!(v.windows(2).all(|p| p[1] - p[0] <= 384));
        }
        prop_assert_eq!(tiles.len(), xs.len() * ys.len());
    }

    // TC-UNIT-FACE-003: letterbox rồi `to_analysis` trả về điểm cũ, lệch ≤ 1e-4 (chuẩn hóa).
    #[test]
    fn letterbox_round_trip(
        fw in 1_u32..4096, fh in 1_u32..4096,
        pick in 0_usize..100, whole in any::<bool>(),
        u in 0.0_f64..1.0, v in 0.0_f64..1.0,
    ) {
        let frame = [fw, fh];
        let (tile, side) = if whole {
            (TileRect { x: 0, y: 0, w: fw, h: fh }, fw.max(fh))
        } else {
            let tiles = tile_grid(frame);
            (tiles[pick % tiles.len()], 512)
        };
        let lb = letterbox(&tile, side, frame, 128);
        for i in 0..2 {
            prop_assert!(lb.content[i] >= 1 && lb.pad[i] + lb.content[i] <= 128);
            // Lề hai bên cân, lệch tối đa 1 px.
            prop_assert!(128 - lb.content[i] - 2 * lb.pad[i] <= 1);
        }
        // Chiều thuận viết lại độc lập: khung px → ô 128².
        let (px, py) = (f64::from(tile.w) * u, f64::from(tile.h) * v);
        let x = f64::from(lb.pad[0]) + px * f64::from(lb.content[0]) / f64::from(tile.w);
        let y = f64::from(lb.pad[1]) + py * f64::from(lb.content[1]) / f64::from(tile.h);
        let p = lb.to_analysis.apply(PointN { x: x as f32, y: y as f32 });
        let want = [
            (f64::from(tile.x) + px) / f64::from(fw),
            (f64::from(tile.y) + py) / f64::from(fh),
        ];
        prop_assert!((f64::from(p.x) - want[0]).abs() <= 1e-4);
        prop_assert!((f64::from(p.y) - want[1]).abs() <= 1e-4);
    }
}

// ───────────── Ghép tile ─────────────

/// Ảnh 2048×1365 nên px ảnh gốc = px `L_A`; `min_px` 8 ⇒ P1 chỉ thấy mặt ≥ 128 px.
fn one_face(face: [f32; 4]) -> Vec<Detection> {
    let scene = Scene {
        size: [2048, 1365],
        faces: vec![face],
    };
    let out = rig(8).detect(&scene, false);
    assert_eq!(out.len(), 1, "face {face:?}");
    let hit = iou(&out[0].bbox, &scene.truth()[0]);
    assert!(hit >= 0.8, "face {face:?}: IoU {hit}");
    out
}

// TC-UNIT-FACE-003: mặt trượt ngang/dọc qua vùng chồng của hai ô luôn cho đúng một hộp trọn.
#[test]
fn face_on_tile_border_gives_one_box() {
    for step in 0..24_u8 {
        let at = 300.0 + 10.0 * f32::from(step);
        one_face([at, 100.0, 100.0, 100.0]);
        one_face([700.0, at, 90.0, 110.0]);
        one_face([at, at, 100.0, 100.0]);
    }
}

// TC-UNIT-FACE-003: hộp sát biên của cả hai ô chồng nhau (vùng chồng 384..512) không bị cả hai
// loại; hộp chạm biên ảnh được giữ.
#[test]
fn border_boxes_without_a_better_tile_are_kept() {
    one_face([385.0, 100.0, 126.0, 100.0]);
    one_face([0.0, 0.0, 100.0, 100.0]);
    one_face([1948.0, 1265.0, 100.0, 100.0]);
}

// TC-UNIT-FACE-003: keypoint đi cùng phép ánh xạ với hộp.
#[test]
fn keypoints_are_mapped_with_the_box() {
    let d = one_face([900.0, 600.0, 100.0, 100.0])[0];
    for k in d.keypoints.0 {
        assert!((k.x - (d.bbox.x + d.bbox.w / 2.0)).abs() < 1e-4);
        assert!((k.y - (d.bbox.y + d.bbox.h / 2.0)).abs() < 1e-4);
    }
}

// TC-UNIT-FACE-003: quy ước pixel khớp `PyramidSource` thật, kể cả lề letterbox của P1.
#[test]
fn boxes_match_a_real_pyramid_source() {
    let (w, h) = (1600_u32, 1000_u32);
    // Nằm trọn trong ô P2 (384, 384); các ô khác cắt nó.
    let face = |x: u32, y: u32| (420..620).contains(&x) && (410..650).contains(&y);
    let data = (0..h)
        .flat_map(|y| (0..w).map(move |x| if face(x, y) { 0.5 } else { 0.01 }))
        .map(|v| [v, v, v, 1.0])
        .collect();
    let l0 = LinearImage { w, h, data };
    let mut pyramid = PreviewPyramid::new(w, h);
    pyramid.build_from(0, &l0).unwrap();
    let Homography { h: hom, h_inv } = Homography::IDENTITY;
    let map = GeomMap {
        src_size: (w, h),
        out_size: (w, h),
        out_scale: 1.0,
        lens: None,
        orient: Orientation::from_exif(1),
        h: hom,
        h_inv,
        crop: CropRect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle_deg: 0.0,
        },
    };
    let src = PyramidSource::new(&pyramid, Some(&l0), &map, "b3:aa", [0; 32]).unwrap();
    let space = AnalysisSpace {
        width_px_full: w,
        height_px_full: h,
        orientation: 1,
        lens_profile_hash: [0; 32],
    };
    let cancel = CancellationToken::new();
    let out = detect_multiscale(&src, &space, &rig(8).detector, false, &cancel).unwrap();
    let truth = RectN {
        x: 420.0 / 1600.0,
        y: 0.41,
        w: 200.0 / 1600.0,
        h: 0.24,
    };
    let hit = out.iter().map(|d| iou(&d.bbox, &truth)).fold(0.0, f32::max);
    assert!(hit >= 0.85, "IoU {hit}");
}

// ───────────── Ảnh nhóm ─────────────

/// 40 mặt, IOD 20–60 px trên ảnh 45MP (rộng mặt ≈ 2,2 × IOD), lệch khỏi lưới đều.
fn group_photo() -> Scene {
    let faces = (0..40_u16)
        .map(|i| {
            let (col, row) = (f32::from(i % 8), f32::from(i / 8));
            let w = 2.2 * (20.0 + 40.0 * f32::from(i * 7 % 40) / 39.0);
            let jitter = f32::from(i * 37 % 97);
            [
                300.0 + 980.0 * col + 3.0 * jitter,
                400.0 + 990.0 * row + 2.0 * jitter,
                w,
                1.2 * w,
            ]
        })
        .collect();
    Scene {
        size: [8256, 5504],
        faces,
    }
}

// TC-INT-FACE-003
#[test]
fn group_mode_finds_every_face_once() {
    let scene = group_photo();
    let rig = rig(5);
    let out = rig.detect(&scene, true);
    assert_eq!(rig.runs(), [1; 1 + 20 + 77]);
    assert_eq!(out.len(), 40);
    for (i, t) in scene.truth().iter().enumerate() {
        let hits = out.iter().filter(|d| iou(&d.bbox, t) >= 0.5).count();
        assert_eq!(hits, 1, "face {i}");
    }
    for (i, a) in out.iter().enumerate() {
        assert!(out[..i].iter().all(|b| iou(&a.bbox, &b.bbox) <= 0.3));
    }

    // Tắt "Ảnh nhóm": P1+P2 đã thấy mặt lớn nên không chạy P3.
    let out = rig.detect(&scene, false);
    assert_eq!(rig.runs().len(), 1 + 20);
    assert!((1..40).contains(&out.len()));
}

// TC-INT-FACE-003: P1+P2 không thấy mặt nào thì P3 tự chạy.
#[test]
fn fine_pass_runs_when_nothing_was_found() {
    let mut scene = Scene {
        size: [8256, 5504],
        faces: vec![[4000.0, 2500.0, 50.0, 60.0]],
    };
    let rig = rig(5);
    assert_eq!(rig.detect(&scene, false).len(), 1);
    assert_eq!(rig.runs().len(), 1 + 20 + 77);
    scene.faces.clear();
    assert!(rig.detect(&scene, false).is_empty());
}

// TC-INT-FACE-003: ảnh ≤ 2048 px không có mức mịn hơn để chạy P3.
#[test]
fn small_photo_has_no_fine_pass() {
    let scene = Scene {
        size: [1500, 1000],
        faces: vec![[600.0, 400.0, 100.0, 100.0]],
    };
    let rig = rig(5);
    assert_eq!(rig.detect(&scene, true).len(), 1);
    assert_eq!(rig.runs().len(), 1 + 4 * 3);
}

// ───────────── Batch, hủy, lỗi ─────────────

// TC-INT-FACE-003: chiều batch −1 trong lock ⇒ gộp ô, kết quả trùng từng bit với chạy tuần tự.
#[test]
fn dynamic_batch_gives_the_same_boxes() {
    let scene = group_photo();
    let batched = rig_with(world(5), -1);
    let out = batched.detect(&scene, true);
    assert_eq!(batched.runs(), [1, 16, 4, 16, 16, 16, 16, 13]);
    assert!(out == rig(5).detect(&scene, true));
}

// TC-INT-FACE-003, DoD: hủy giữa hai ô trả về ≤ 200 ms dù lần chạy đang dở lâu hơn.
#[test]
fn cancel_between_tiles_is_fast() {
    let slow = World {
        run_time: Duration::from_millis(600),
        ..world(5)
    };
    let rig = rig_with(slow, 1);
    let (scene, cancel) = (group_photo(), CancellationToken::new());
    let (result, took) = thread::scope(|s| {
        let job = s.spawn(|| {
            let result =
                detect_multiscale(&scene, &scene.space(), &rig.detector, true, &cancel).map(drop);
            (result, Instant::now())
        });
        while rig.world.runs.lock().unwrap().len() < 2 {
            thread::sleep(Duration::from_millis(1));
        }
        let cancelled = Instant::now();
        cancel.cancel();
        let (result, end) = job.join().unwrap();
        (result, end - cancelled)
    });
    assert!(matches!(result, Err(FaceError::Cancelled)));
    // The run in flight lasts 600 ms: the debug limit stays under it.
    assert!(
        took <= Duration::from_millis(if cfg!(debug_assertions) { 500 } else { 200 }),
        "{took:?}"
    );
    assert_eq!(rig.runs().len(), 2);
}

// TC-INT-FACE-003: lỗi model giữ nguyên mã của M02 (REQ-M03-16).
#[test]
fn model_errors_keep_their_code() {
    let absent = World {
        installed: false,
        ..world(5)
    };
    let (scene, cancel) = (group_photo(), CancellationToken::new());
    let detector = rig_with(absent, 1).detector;
    let result = detect_multiscale(&scene, &scene.space(), &detector, false, &cancel);
    assert!(matches!(result, Err(FaceError::Ai(e)) if e.code() == "E_MODEL_REQUIRED"));
}

// TC-INT-FACE-003: entry lock không đúng I/O của BlazeFace short bị từ chối khi tạo detector.
#[test]
fn wrong_model_io_is_rejected() {
    let service = Arc::new(InferenceService::new(FakeHost(Arc::new(world(5)))).unwrap());
    let new = |entry: &LockEntry| {
        BlazeFaceShort::new(Arc::clone(&service), entry, Priority::Interactive, 0.5)
    };
    assert_eq!(new(&lock_entry(1)).unwrap().input_size(), 128);
    let mut entry = lock_entry(1);
    entry.io = None;
    assert!(matches!(new(&entry), Err(FaceError::Ai(AiError::Lock(_)))));
    for (input, axis) in [(true, 1), (true, 0), (false, 1)] {
        let mut entry = lock_entry(1);
        let io = entry.io.as_mut().unwrap();
        let list = if input {
            &mut io.inputs
        } else {
            &mut io.outputs
        };
        list[0].shape[axis] = 192;
        assert!(matches!(new(&entry), Err(FaceError::Ai(AiError::Lock(_)))));
    }
}
