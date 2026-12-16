# Hợp đồng nháp `InferenceBackend` + I/O MediaPipe (SPEC-F03)

| Mục | Nội dung |
|---|---|
| Mục đích | Trừu tượng runtime suy luận để đổi DML/WinML/CPU/tract không ảnh hưởng core (ADR-006 "giảm thiểu", NFR-064); đủ cho spike đo, bản chốt ở SPEC-M02 sau ADR-013 (đề xuất) |
| Trạng thái | Draft (spike) |
| Liên quan | `docs/04-architecture/04_AI_SUBSYSTEM.md`, `01_REPO_STRUCTURE.md` §2 (trait trong `literaw-core`, impl ở `literaw-ai`) |

## 1. Trait (Rust)
```rust
pub enum Provider { DirectMl { adapter_luid: Option<u64> }, WinMl, OrtCpu { threads: u16 }, Tract }
pub enum Precision { Fp32, Fp16 }

pub struct TensorSpec { pub name: String, pub shape: Vec<i64>, pub dtype: DType, pub layout: Layout /* Nhwc|Nchw */ }
pub struct ModelInfo { pub id: String, pub sha256: [u8; 32], pub inputs: Vec<TensorSpec>, pub outputs: Vec<TensorSpec> }

pub struct SessionStats { pub create_ms: f32, pub provider_used: Provider, pub nodes_per_provider: Vec<(String, u32)>, pub vram_delta_mb: Option<f32> }

pub trait InferenceBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn available(&self) -> Result<Vec<Provider>, AiError>;      // probe, không panic
    fn load(&self, model_path: &Path, info: &ModelInfo, p: Provider, prec: Precision) -> Result<Box<dyn Session>, AiError>;
}
pub trait Session: Send {
    fn run(&mut self, inputs: &[TensorView<'_>]) -> Result<Vec<TensorOwned>, AiError>; // trả AiError::NonFinite nếu NaN/Inf
    fn stats(&self) -> &SessionStats;
}

#[derive(thiserror::Error, Debug)]
pub enum AiError {
    #[error("provider unavailable: {0}")] ProviderUnavailable(String),
    #[error("model integrity")] Integrity,                 // sha256 ≠ models.lock.json
    #[error("unsupported op: {0}")] UnsupportedOp(String),
    #[error("non-finite output")] NonFinite,
    #[error("runtime: {0}")] Runtime(String),
}
```
- `load` SHALL kiểm sha256 với `models.lock.json` trước khi tạo session (NFR-045) → `AiError::Integrity` (map `E_MODEL_INTEGRITY`).
- Panic trong runtime được bắt bằng `catch_unwind` ở biên `InferenceService` (01_ARCH §6.4); crash driver → v1.1 worker process.

## 2. Thứ tự fallback (mặc định đề xuất — chốt bởi ADR-013 (đề xuất))
`DirectMl(dGPU VRAM lớn nhất) → DirectMl(iGPU) → OrtCpu → Tract` ; mỗi lần rơi xuống ghi `fallback_reason` (event `dev://degraded {reason:'cpu_fallback'}` ở sản phẩm, 05_API_CONTRACTS §5).

## 3. I/O MediaPipe (giá trị dự kiến — xác minh và cập nhật trong T-F03-02)
| Model | Input | Chuẩn hóa | Output | Hậu xử lý |
|---|---|---|---|---|
| face_detector (short-range) | `[1,128,128,3]` f32 NHWC | ghi theo metadata TFLite | regressors `[1,896,16]`, scores `[1,896,1]` | sigmoid score; giải box + 6 keypoint theo 896 anchor SSD; NMS (IoU 0,3); ngưỡng score 0,5 |
| face_landmarks | `[1,256,256,3]` f32 NHWC, ROI xoay theo đường hai mắt, mở rộng 1,5× | ghi theo metadata | landmarks `[1,1,1,1434]` (478×3), face flag | đưa về toạ độ ảnh bằng ma trận affine nghịch |
| selfie_multiclass_256 | `[1,256,256,3]` f32 NHWC, letterbox | ghi theo metadata | `[1,256,256,6]` | softmax/argmax; lớp: 0 bg, 1 hair, 2 body-skin, 3 face-skin, 4 clothes, 5 others |
Bảng này là **giả định cần kiểm** (đọc từ metadata model khi chuyển đổi); mọi sai khác ghi vào verification và sửa hợp đồng.

## 4. Bất biến test
1. Cùng input → cùng output giữa lần chạy (CPU: bit-exact; GPU: sai khác ≤ ngưỡng parity).
2. Không NaN/Inf; nếu có → `NonFinite` → fallback.
3. Không ghi tensor/ảnh khuôn mặt ra ngoài thư mục kết quả cục bộ.
