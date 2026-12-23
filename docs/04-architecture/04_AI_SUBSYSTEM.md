# 04 — AI Subsystem

> **DEC-004 (2026-12-16):** BiSeNet/CelebAMask-HQ không được phân phối (dataset phi thương mại). Bản 1.0 dùng MediaPipe Selfie Multiclass (da/tóc) + polygon từ Face Landmarker (mắt/mày/môi/miệng) + guided filter. Mọi nhắc tới class BiSeNet bên dưới hiểu là class tương ứng của Track A. Xem `14-spec-driven/06_CONSISTENCY_DECISIONS.md`.


- **Mục đích:** Thiết kế chạy mô hình AI cục bộ (ONNX Runtime + DirectML), registry, tải model, VRAM budget, quantization, danh sách model & cổng giấy phép.
- **Phạm vi:** `literaw-ai`.
- **Chủ sở hữu:** AI/Retouch Engineer
- **Trạng thái:** Draft
- **Liên kết:** [ADR-006](adr/ADR-006-onnx-runtime-directml.md), [05_RETOUCH_ENGINE](05_RETOUCH_ENGINE.md), [07_SECURITY_PRIVACY_ARCH](07_SECURITY_PRIVACY_ARCH.md)

## 1. Kiến trúc
```mermaid
flowchart TD
  REQ["AiRequest{task, image_ref, roi, params}"] --> SVC["InferenceService"]
  SVC --> REG["ModelRegistry\n(models.json, trạng thái local)"]
  SVC --> BUD["VramBudgeter"]
  SVC --> CACHE["ResultCache\n(key=image_hash+model_id+ver+roi+params)"]
  SVC --> POOL["SessionPool (ort::Session per model)"]
  POOL --> EP{"Execution Provider"}
  EP -->|"mặc định"| DML["DirectML (DX12)"]
  EP -->|"fallback"| CPU["CPU EP (+ XNNPACK/oneDNN nếu có)"]
  REG --> DL["ModelDownloader\n(CDN, resume, sha256, ed25519)"]
```
- Crate `ort` 2.x (bind ONNX Runtime 1.20+), bật feature `directml`; DLL `onnxruntime.dll` + `DirectML.dll` đóng gói cùng installer (dynamic load, `ORT_DYLIB_PATH`), kiểm sha256 lúc build.
- Mỗi model 1 `Session` lazy-load; **unload** sau 60 s idle hoặc khi VRAM áp lực. Tối đa 2 model resident.
- Chạy trên `ai-pool` riêng (01 §5), tile-based khi ảnh lớn; suy luận ở độ phân giải của model (ảnh ROI resize + letterbox) rồi **upsample mask** bằng guided-filter theo ảnh (edge-aware).
- Thứ tự EP: DirectML (device 0 hoặc GPU rời được chọn theo `DXGI` adapter có VRAM lớn nhất) → CPU. Không dùng CUDA/TensorRT (tránh ràng buộc & kích thước).

## 2. Model Registry
`models/models.lock.json` là manifest duy nhất (DEC-001), nhúng vào app lúc build (bản release chỉ giữ entry `ship: true`). Bản cập nhật qua CDN phải có chữ ký ed25519 (`models.lock.json.sig`) và `lock_seq` tăng. Schema: `models/models.lock.schema.json`; `schema_version` 1 chỉ dành cho dev, bản release cần v2 (CHG-0034; chuyển bằng `speclint models migrate-v2`).
```json
{
  "schema_version": 2,
  "lock_seq": 1,
  "generated_by": "…",
  "blocklist": [],
  "models": [{
    "id": "example-segmenter", "version": "1.0.0", "task": "selfie_multiclass",
    "source": {"url": "https://…", "retrieved_on": "2026-12-16"},
    "licenses": {
      "code":    {"id": "Apache-2.0", "evidence": [{"ref": "https://…", "grade": "primary"}]},
      "weights": {"id": "Apache-2.0", "evidence": [{"ref": "https://…", "grade": "primary"}]},
      "dataset": {"id": "LicenseRef-Proprietary-Owned", "evidence": [{"ref": "…", "grade": "primary"}]}
    },
    "verdict": "GREEN", "commercial": "yes",
    "pre_post_impl": "example.segmenter@1",
    "io": {"inputs":  [{"name": "input",  "shape": [1,256,256,3], "dtype": "f32", "layout": "nhwc"}],
           "outputs": [{"name": "output", "shape": [1,256,256,6], "dtype": "f32", "layout": "nhwc"}],
           "norm": "rgb01", "color": "srgb8", "canary": {"seed": 42, "tol_max_abs": 0.01}},
    "requirements": {"min_vram_mb": 64, "opset": 17, "providers": ["directml", "cpu"]},
    "files": [{"name": "model.fp16.onnx", "sha256": "…", "size": 1, "format": "onnx", "precision": "fp16",
               "url_path": "v1/example-segmenter/1.0.0/model.fp16.onnx", "bundled": false}],
    "notice_files": ["LICENSE", "NOTICE"], "ship": true, "dev_only": false
  }]
}
```
- Cổng license (CI `speclint models` và runtime): đủ 3 license `code`/`weights`/`dataset` kèm bằng chứng; `RED` bị cấm; `YELLOW` cần `approval`.
- Ở v2, entry `ship: true` phải có `io`, `requirements`, `pre_post_impl`, và mỗi file có `url_path` hoặc `bundled: true` (`MODEL_IO_MISSING`).

## 3. Tải model lười (lazy download)
Hợp đồng command/event/lỗi: `specs/features/SPEC-M02-ai-runtime-model-registry/contracts/ipc-ai.md`.
```mermaid
sequenceDiagram
  participant UI
  participant AI as InferenceService
  participant DL as Downloader
  participant CDN
  UI->>AI: ai_model_ensure({modelId})
  AI-->>UI: ai://model-required {sizeBytes, license, attribution, offline}
  UI->>UI: Dialog xin phép tải (tên, dung lượng, "chạy hoàn toàn trên máy bạn")
  UI->>DL: ai_model_download({modelId}) → {jobId}
  DL->>CDN: GET {MODELS_HOST}/url_path (Range, resume) → .part
  DL->>DL: sha256 == files[].sha256 ?
  DL-->>UI: job://progress{kind:'download'} → job://done → ai://model-ready
  AI->>AI: load Session khi cần
```
- HTTPS, `Range` resume, retry exponential; ghi `.part` rồi rename sau khi **sha256 khớp**. Sai hash → xóa, báo `E_MODEL_INTEGRITY`. Hủy bằng `job_cancel{jobId}`.
- Offline: `ai_model_import_offline` nhập gói model; file được xác minh sha256 như khi tải.
- Model đóng gói trong installer đánh dấu `bundled: true`.
- Thu hồi (kill-switch): `revoked: true` trong lock đã ký → app chặn chạy model đó, không đụng dữ liệu đã tạo.

## 4. VRAM budgeting & lập lịch
| Cấu hình GPU | Chính sách |
|---|---|
| dGPU ≥ 6 GB | 2 model đồng thời; fp16; DML |
| dGPU 3–6 GB | 1 model resident; tile 384² cho inpaint/denoise; unload khi chuyển tác vụ |
| iGPU/shared | 1 model, ưu tiên model int8/fp16 nhỏ; tile 256²; cảnh báo thời gian |
| Không DX12 / lỗi DML | CPU EP; tính năng nặng (AI denoise, LaMa lớn) hiển thị "chậm" + ước lượng |
- `VramBudgeter` đọc `DXGI QueryVideoMemoryInfo` (Budget/CurrentUsage) mỗi 5 s; dành chỗ cho wgpu: `ai_budget = min(0.4·VRAM_budget, 1.2GB)`. Nếu `model.min_vram_mb` > ai_budget → chọn biến thể nhỏ (int8) hoặc CPU.
- Hàng đợi ưu tiên: (1) mask tương tác (face parsing/subject) – độ trễ thấp, (2) retouch auto, (3) AI denoise/inpaint lớn (nền, hủy được).
- Điều phối với render: AI chạy trên queue DirectML riêng; nếu `render-thread` đo frame time > 50 ms trong khi AI chạy → AI giảm priority/tile nhỏ hơn.

## 5. Quantization
| Kiểu | Khi dùng | Công cụ | Kiểm chất lượng |
|---|---|---|---|
| fp32 | CPU fallback tham chiếu | gốc | – |
| **fp16** | mặc định DirectML (bộ nhớ ½, nhanh) | `onnxconverter-common` float16 + giữ op nhạy cảm fp32 | mIoU giảm ≤ 0.5% (segmentation), ΔE00/SSIM ảnh ≥ 0.995 (inpaint/denoise) |
| int8 (QDQ) | blemish detector, face detector nhỏ; CPU path | `onnxruntime.quantization` (static, calib 200 ảnh VN) | mIoU ≤ −1.5% |
Mỗi biến thể là 1 `file` riêng trong registry (`precision`). Pipeline CI "model-qa" so output fp32 vs fp16 vs int8 trên tập kiểm.

## 6. Danh sách model & cổng giấy phép
| Task | Model đề xuất | Kích thước ≈ | License (cần xác minh) | Vai trò | Ghi chú |
|---|---|---|---|---|---|
| Face detection | YuNet (OpenCV Zoo) hoặc BlazeFace (MediaPipe) | 0.3–1 MB | MIT / Apache-2.0 | Tìm mặt trước mọi bước | Bundled |
| Face landmarks | **MediaPipe Face Landmarker** (478 điểm, `face_landmarks_detector` + blendshape bỏ) → chuyển ONNX (tf2onnx) | 3.7 MB | Apache-2.0 | Liquify, eye/teeth, mặt nạ | Bundled; chuyển đổi cần kiểm tra output tương đương |
| Face/person parsing | **Track A: MediaPipe Selfie Multiclass** (da/tóc) + polygon Face Landmarker (mắt/mày/môi/miệng) + guided filter (DEC-004). BiSeNet/CelebAMask-HQ **không dùng** (dataset phi thương mại) | ~16 MB | Apache-2.0 | Skin/hair + bộ phận mặt | Track B (train riêng) v1.1; entry registry thật ở SPEC-M02/M04 (Q14) |
| Subject/person segmentation | **MODNet** (Apache-2.0) / **BiRefNet-lite** (MIT) / SAM2-tiny (Apache-2.0) | 25–100 MB | kiểm tra từng weights | Mask chủ thể, nền | Chọn 1 mặc định + 1 chất lượng cao |
| Sky segmentation | Sky-seg nhỏ (U²-Net-sky/ DeepLabV3-mobile train ADE20K) | 5–20 MB | cần kiểm | Mask trời | Dataset ADE20K non-commercial → ưu tiên train lại hoặc dùng heuristic + SAM2 prompt |
| Inpaint | **LaMa-Fourier (big-lama) ONNX** | 200 MB fp32 / 100 MB fp16 | Apache-2.0 | Xóa vật thể/blemish lớn | Chạy ROI 512²; blemish nhỏ dùng patch-based cổ điển trước |
| Blemish detector | Mô hình YOLO-n/segmentation nhỏ **tự train** + heuristic (local contrast + a* đỏ) | 3–6 MB int8 | Tự sở hữu (dữ liệu tự thu có consent) | Tìm mụn/đốm | Tránh Ultralytics AGPL: dùng YOLOX (Apache-2.0) hoặc RT-DETR/NanoDet |
| AI denoise | NAFNet-width32 / SCUNet / mô hình kiểu `rawdenoise-nind` | 17–60 MB | MIT (NAFNet), Apache-2.0 (SCUNet) – xác minh | Giảm nhiễu ISO cao | Tile 512, overlap 32 |
| X-Trans demosaic NN (tùy) | X-veon | ~10 MB | kiểm tra | Fuji | v2 |
| Auto-tone (v1) | Mô hình nhỏ dự đoán params | 5 MB | Tự train | One-click | v1 |

### 6.1 License gate checklist (bắt buộc trước khi model vào registry)
- [ ] 1. License **code** cho phép sử dụng thương mại, phân phối lại weights (MIT/Apache-2.0/BSD; **loại**: CC-BY-NC, AGPL, GPL ràng buộc lan, "research only").
- [ ] 2. License **dữ liệu huấn luyện** (CelebAMask-HQ, ADE20K, FFHQ-… ) cho phép dùng thương mại với weights; nếu không rõ → ghi rủi ro, hỏi pháp lý (`11-legal`), thay model.
- [ ] 3. Lưu `source_url`, commit/tag, ngày xác minh, người duyệt trong `models/LICENSES/<id>.md` + trích trong About/Open-source notices.
- [ ] 4. Weights nguồn gốc rõ ràng (repo chính thức/tác giả); sha256 ghi lại.
- [ ] 5. Không chứa PII/ảnh người trong weights; không có điều khoản "no use for face recognition" bị vi phạm (ta chỉ **parsing/landmark**, không nhận dạng danh tính; ghi rõ trong chính sách riêng tư).
- [ ] 6. Kiểm tra model card về thiên lệch (bias) trên da châu Á/da sẫm; chạy bộ kiểm "skin-tone fairness" (mIoU theo Fitzpatrick) – chênh ≤ 5%.
- [ ] 7. Chuyển đổi ONNX giữ nguyên giấy phép + ghi "derivative"; công cụ chuyển đổi (tf2onnx…) không áp thêm hạn chế.
- [ ] 8. Attribution đã thêm vào `THIRD_PARTY_NOTICES`.
- [ ] 9. Hiệu năng đạt ngưỡng ở iGPU (est_ms trong registry), chất lượng đạt ngưỡng (model-qa).
- [ ] 10. Chữ ký + CDN path + revocation flag đã cấu hình (Terraform: 09-devops).
- Kết quả gate lưu `models/gates/<id>.yaml` — CI fail nếu thiếu mục nào = true.

## 7. Cache kết quả AI
- Mask (R8, nén zstd) lưu `%LOCALAPPDATA%/LiteRAW/cache/ai/<image_hash>/<task>_<model_ver>.mask.zst`; tối đa 2 GB LRU; có thể xóa trong Cài đặt.
- Sidecar chỉ lưu **tham chiếu + hash** (`mask:{source:"ai:face_skin", model:"…@1.0.0"}`), không nhúng mask lớn; nếu cache mất → tính lại (xác định, cùng model → cùng kết quả ±fp16).
- Mask người dùng chỉnh tay (brush bổ sung) lưu dạng delta RLE trong sidecar.

## 8. Chất lượng & guardrails
- Face parsing độ tin cậy thấp (<0.6 điểm) → ẩn nút "Smooth da tự động", gợi ý brush da thủ công.
- Không chạy AI trên ảnh khi không có consent tải model; nhắc rõ "xử lý cục bộ, không tải ảnh lên".
