---
id: PLAN-F03
spec: SPEC-F03
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-F03 (Spike AI runtime)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Suy luận cục bộ; tải model chỉ một lần lúc chuẩn bị spike; REQ-F03-09 kiểm khi chặn mạng |
| 3 Hiệu năng | ✔ | Đo latency/VRAM so ngân sách Track A (spec §5) |
| 4 Chính xác | ✔ | Parity ONNX↔TFLite và fp16↔fp32 (TC-GOLD-SPKAI-*) |
| 7.4 Đa dạng da | ✔ (một phần) | Bộ parity đa tông da; độ đúng thật để SPEC-M04 |
| 8.3 License model | ✔ | `models.lock.json` 3 license trước khi chạy; `dev_only` — không vào bản phát hành |
| 9 Clean-room | ✔ | Pipeline MediaPipe hiện thực từ tài liệu/model card công khai + mã Apache-2.0 của MediaPipe (được phép đọc; ghi attribution nếu chuyển thể); **không** dùng script GPL (vd. darktable-ai) |
| 12 Ổn định | ✔ | Lỗi EP/NaN → fallback CPU, không crash |
| 13 Quy trình | ✔ | Spike, time-box, nhánh `spike/` |

## 2. Thiết kế
### 2.1 Thành phần thí nghiệm
```mermaid
flowchart LR
  TF[TFLite chính thức<br/>face_landmarker.task<br/>selfie_multiclass_256x256.tflite] --> CV[export_onnx.py<br/>TFLite→ONNX fp32/fp16]
  TF --> REF[TFLite interpreter<br/>reference outputs]
  CV --> PAR[parity.py<br/>NME / IoU / max-abs]
  REF --> PAR
  CV --> H[spike-ai-bench (Rust)]
  subgraph H [spike-ai-bench]
    PRE[preprocess: letterbox 128²/256², ROI affine xoay theo mắt] --> BK{InferenceBackend}
    BK --> O1[O1 ort + DirectML EP]
    BK --> O2[O2 WinML]
    BK --> O3[O3 ort CPU EP]
    BK --> O4[O4 tract]
    O1 & O2 & O3 & O4 --> POST[postprocess: anchors+NMS, 478 landmarks, argmax 6 lớp]
  end
  POST --> J[JSON ai-bench-result + overlay cục bộ]
```
### 2.2 Model & pipeline
| Model | Nguồn | Input (dự kiến, xác minh khi chuyển) | Output | Ghi chú |
|---|---|---|---|---|
| Face Detector (BlazeFace short-range) | trong `face_landmarker.task` | 1×128×128×3 float [−1,1] hoặc [0,1] | box regressors + scores theo anchors (896) | Anchor SSD sinh theo tham số công khai; NMS/weighted NMS |
| Face Landmarks (478) | trong `face_landmarker.task` | 1×256×256×3 (ROI xoay) | 478×3 landmarks + face flag | Dùng cho polygon mắt/mày/môi (Track A) |
| Selfie Multiclass | `selfie_multiclass_256x256.tflite` | 1×256×256×3 | 1×256×256×6 (bg, hair, body-skin, face-skin, clothes, others) | Có thể chứa op tùy biến → rủi ro chuyển đổi |
- Layout NHWC (TFLite) → giữ NHWC trong ONNX (tránh transpose tốn) hoặc chèn transpose; ghi lựa chọn và ảnh hưởng latency DML.
- Tiền/hậu xử lý viết **một lần** bằng Rust thuần (dùng chung cho mọi backend) để so sánh công bằng; latency báo cáo **tách**: pre / infer / post.

### 2.3 Ma trận chạy
| Máy | Mô tả | OS | Backend | Bắt buộc trong time-box |
|---|---|---|---|---|
| M-I | Intel iGPU (UHD 620/630 hoặc Iris Xe) | Win 11 | O1, O3, O4 | ✔ |
| M-B | GTX 1650 (Tier B) | Win 10 22H2 **hoặc** Win 11 | O1, O2, O3, O4 | ✔ |
| M-A | RTX 3060 (Tier A) | Win 11 | O1, O2, O3 | ✔ |
| M-R | AMD (RX 6600 / Radeon 680M) | Win 11 | O1, O3 | nếu có máy |
| M-10 | bất kỳ GPU | **Win 10 22H2** | O1, O2 | ✔ (một máy, có thể trùng M-B) |
| CI | `windows-latest` (WARP + CPU) | Windows Server | O1-WARP, O3 | ✔ (smoke) |
| WSL | dev Linux | Ubuntu 24.04 | O3, O4 | tham khảo |
Mỗi ô: 3 model × {fp32, fp16} (fp16 chỉ GPU) × 100 lần ấm sau 10 lần warm-up; cold session đo 3 lần (khởi động lại tiến trình). Ghi driver GPU, Windows build, ORT version, DirectML version.

### 2.4 Bộ ảnh parity
- 60 ảnh: 30 ảnh chân dung **có quyền sử dụng** (ảnh tự chụp nội bộ có đồng ý hoặc ảnh CC0/public domain đã xác minh), đa tông da (Fitzpatrick I–VI, ưu tiên người Á) + 30 ảnh tổng hợp/biến đổi (xoay ±30°, ngược sáng, đeo kính). Không commit ảnh khuôn mặt vào git công khai; lưu LFS nội bộ với MANIFEST (nguồn, đồng ý/license).
- Metric: NME = mean‖p_onnx − p_tflite‖ / IOD (IOD = khoảng cách tâm hai mắt từ TFLite); IoU từng lớp (argmax); max-abs logits.

### 2.5 OSS & công cụ (đối chiếu BOM §16 #7, #8)
| Thành phần | Vai trò | License | Trong BOM? | Ghi chú |
|---|---|---|---|---|
| `ort` 2.0.0-rc.15 (ghim chính xác) | Binding ORT | MIT OR Apache-2.0 ✔ | ✔ #7 | feature `directml`, `load-dynamic` |
| ONNX Runtime (DirectML build) | Runtime | MIT ✔ | ✔ #7 | phiên bản tương thích `ort` (Q3) |
| DirectML | EP GPU | MIT (repo) ✔; tái phân phối **?** | ✔ #7 | Legal Q4; chế độ bảo trì |
| WinML (Windows ML / Windows App SDK) | Backend O2 | Microsoft EULA **?** | ✘ (REF trong catalog §7) | Q4, Q7 |
| `tract` | CPU thuần Rust | MIT OR Apache-2.0 ✔ | ✔ #7 (fallback) | |
| `windows` crate | WinRT/DXGI (VRAM) | **?** | ✘ | license gate |
| MediaPipe models | Face Landmarker, Selfie Multiclass | Apache-2.0 (code ✔; weights theo Google, Multiclass cần xác nhận văn bản) | ✔ #8 | YELLOW, `dev_only` |
| tf2onnx (hoặc tương đương) | Chuyển đổi | **?** (Apache-2.0 theo hiểu biết) | ✘ | dev-only Python venv |
| TensorFlow Lite runtime / `ai-edge-litert` | Reference | **?** (Apache-2.0 theo hiểu biết) | ✘ | dev-only |
| `onnx`, `onnxconverter-common` | checker, fp16 | **?** (Apache-2.0 / MIT theo hiểu biết) | ✘ | dev-only |
(**?** = chưa xác minh trong OSS catalog; T-F03-01 xác minh trước khi dùng.)

### 2.6 Ma trận quyết định
Gate không đạt = loại backend khỏi vai trò "mặc định" (vẫn có thể là fallback).
| Tiêu chí | Trọng số | Gate | O1 ORT+DML | O2 WinML | O3 ORT CPU | O4 tract |
|---|---|---|---|---|---|---|
| Chạy đúng (parity) cả 3 model trên mọi máy bắt buộc | 25 | ✔ | … | … | … | … |
| Chạy trên Windows 10 22H2 (NFR-022) | 15 | ✔ (cho mặc định) | … | … | … | … |
| Latency đạt ngân sách §5 trên Tier B (GPU cho O1/O2; CPU cho O3/O4) | 20 | ✔ (cho mặc định) | … | … | … | … |
| VRAM/RAM trong ngân sách | 10 | | … | … | … | … |
| Kích thước phân phối | 10 | | … | … | … | … |
| Rủi ro dài hạn (bảo trì nhà cung cấp, RC API) | 10 | | … | … | … | … |
| Độ phức tạp tích hợp Rust (`unsafe`, COM/WinRT, cùng API CPU/GPU) | 10 | | … | … | … | … |
| **Tổng (max 500)** | 100 | | … | … | … | … |
**Luật quyết định:**
1. Backend **mặc định** = điểm cao nhất trong các backend GPU qua mọi Gate; **fallback 1** = O3 ORT CPU (cùng API, không thêm runtime) trừ khi O4 tốt hơn rõ (≥ 20% nhanh hơn hoặc nhỏ hơn đáng kể) và đủ op.
2. Nếu O2 WinML tốt hơn O1 nhưng **không** chạy Win10 22H2 → ADR ghi "O1 mặc định 1.0, O2 thử qua feature flag trên Win11; xem lại khi bỏ hỗ trợ Win10" (giảm rủi ro DML bảo trì).
3. Nếu không backend GPU nào qua Gate latency trên Tier B nhưng CPU đạt ngân sách CPU → Track A chạy CPU-only cho 1.0 (model nhỏ), GPU tùy chọn.
4. Nếu chuyển đổi Selfie Multiclass thất bại trong time-box → báo AI/PO: dùng Selfie Segmenter 2 lớp + skin cổ điển (BLK-008 §8.4) cho tiếp M04, mở task riêng xử lý op.
5. Mọi model chỉ được `ship: true` sau Legal approval (SPEC-F00 REQ-F00-15/16).

### 2.7 Lịch time-box
| Ngày | Sáng | Chiều | Cuối ngày |
|---|---|---|---|
| D1 | T-F03-01 tải model + lock entries + venv; T-F03-02 chuyển đổi | T-F03-02 parity; T-F03-03 harness khung + O3 | ONNX fp32/fp16 + parity; O3 chạy trên WSL/Windows |
| D2 | T-F03-03 O1 DML + VRAM + node assignment | T-F03-04 O4 tract; T-F03-06 workflow CI WARP | O1/O3/O4 chạy trên 1 máy Windows + CI |
| D3 | T-F03-07 chạy ma trận máy (song song); T-F03-05 WinML probe (≤ ½ ngày) | T-F03-08 phân tích + ADR-013 (đề xuất) | Quyết định |

## 3. Contracts
- `contracts/inference-backend.md` — trait + I/O tensor + fallback order (nháp; chốt ở SPEC-M02).
- `contracts/ai-bench-result.schema.json` — kết quả.
- `contracts/models.lock.f03.json` — entry đề xuất (sha256 điền khi tải).
- `contracts/ci/spike-ai.yml` — workflow smoke.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | anchor generation + NMS (so bảng anchor tham chiếu), giải landmark, argmax, thống kê p50/p95, validator schema | TC-UNIT-SPKAI-001…002 |
| Golden | parity ONNX fp32↔TFLite; fp16↔fp32 | TC-GOLD-SPKAI-001…002 |
| Integration | lock gate; chuyển đổi; fallback lỗi GPU/NaN; WinML probe; offline; CI WARP | TC-INT-SPKAI-001…007 |
| Perf | ma trận latency/VRAM/RAM; tract vs ORT CPU; kích thước gói | TC-PERF-SPKAI-001…003 |
| E2E | n/a | — |
| Bias | không đo độ đúng; chỉ kiểm parity không lệch theo nhóm tông da (chênh NME giữa nhóm ≤ 0,2% IOD) | TC-GOLD-SPKAI-001 |

## 5. Rollout (đầu ra spike)
- Không merge mã spike. PR tài liệu vào `main`: `verification.md`, `report.md`, `docs/04-architecture/adr/ADR-013-ai-inference-backend.md` (status `proposed`, supersede/cập nhật ADR-006), `models/models.lock.json` 2 entry `dev_only` (sau T-F00-13), cập nhật RISK-005 và BLK-008 (Track A: chuyển đổi khả thi?).
- `contracts/inference-backend.md` → đầu vào SPEC-M02/M03; `export_onnx.py` được review và chuyển sang `models/scripts/` trong task của SPEC-M03.
- Kết quả JSON = baseline cho job `model-qa.yml` (IMP-AI-011) sau này.

## 6. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| Op tùy biến MediaPipe không chuyển được | Thử: thay op bằng phân rã chuẩn (ConvTranspose + Add) qua sửa graph; time-box 3 giờ/model; luật quyết định 4 |
| Pipeline detector→landmark tự viết sai (anchors/ROI) | So từng tầng với TFLite (box, ROI, landmark) thay vì chỉ đầu ra cuối |
| DML chọn nhầm GPU (iGPU thay dGPU) | Chọn adapter DXGI có VRAM lớn nhất (04_AI_SUBSYSTEM §1), ghi adapter thực tế |
| WinML không gọi được từ Rust trong ½ ngày | Ghi "không kết luận"; đề xuất spike riêng Sprint 2 nếu DML có dấu hiệu rủi ro |
| fp16 sai trên iGPU cũ | Ghi theo máy; đề xuất blocklist/ép fp32 (ADR-006 hệ quả) |
| Thiếu máy (BLK-007) | Q8; tối thiểu M-I + M-B + CI; còn lại "không kết luận" |
| `ort` RC đổi API | Ghim `=2.0.0-rc.15`; ghi API dùng |
