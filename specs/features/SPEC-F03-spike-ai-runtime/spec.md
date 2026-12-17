---
id: SPEC-F03
title: "Spike & ADR: AI runtime — ort + ONNX Runtime (DirectML) vs WinML vs CPU (ORT CPU / tract) với MediaPipe Face Landmarker + Selfie Multiclass"
status: Approved            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
owner: AI/Retouch Engineer (A/R) · Tech Lead (C) · QA (ma trận GPU) · Legal (license model/DirectML)
kind: spike
timebox: 3 ngày làm việc (D3–D5 Sprint 0; D6 dự phòng viết ADR)
refs:
  fr: [FR-065, FR-067, FR-078, FR-102]
  us: [US-051, US-053, US-067]
  nfr: [NFR-011, NFR-018, NFR-021, NFR-022, NFR-023, NFR-025, NFR-045, NFR-046, NFR-049, NFR-064]
  adr: [ADR-006]
  risk: [RISK-004, RISK-005]
  blk: [BLK-007, BLK-008]
  imp: [IMP-AI-001, IMP-AI-005, IMP-AI-011]
---
# SPEC-F03 — Spike: AI runtime + MediaPipe (ONNX) trên ma trận GPU

## 1. Bối cảnh & mục tiêu
ADR-006 chọn ONNX Runtime + DirectML qua crate `ort`, CPU fallback. PROJECT_BRIEF v0.2 bổ sung: **DirectML đang ở chế độ bảo trì** → CPU fallback bắt buộc, **phải đánh giá WinML** trong spike này và cập nhật ADR-006; mô hình face/skin cho 1.0 là **Track A** (giải BLK-008): MediaPipe **Face Landmarker** (478 điểm) + **Selfie Multiclass** (6 lớp) chuyển từ TFLite chính thức sang ONNX. Spike chứng minh bằng số đo: (1) chuyển đổi TFLite→ONNX giữ đúng kết quả; (2) runtime nào chạy ổn định trên ma trận GPU Windows (Intel iGPU, GTX 1650, RTX 3060, + AMD nếu có, + WARP/CPU) với latency/VRAM đạt ngân sách; (3) chi phí đóng gói; (4) rủi ro dài hạn (DirectML bảo trì, WinML yêu cầu OS). Đầu ra: báo cáo, ma trận quyết định, bản nháp ADR-013 (đề xuất) (cập nhật/supersede ADR-006), entry `models.lock.json` (dev_only) cho 2 model.

**Câu hỏi spike:**
- SQ1. TFLite → ONNX (opset ≥ 17) cho Face Detector (BlazeFace short-range), Face Landmarks và Selfie Multiclass có thành công và **tương đương** TFLite reference (landmark NME, mask IoU) ở fp32 và fp16 không? Có op tùy biến MediaPipe cần xử lý riêng không?
- SQ2. `ort` + ORT DirectML EP chạy cả 3 model trên mọi GPU trong ma trận, bao nhiêu node rơi về CPU, latency/VRAM bao nhiêu?
- SQ3. WinML (Windows ML) có dùng được từ Rust và chạy trên **Windows 10 22H2** (NFR-022) không? Latency/kích thước so với ORT+DML?
- SQ4. CPU path: ORT CPU EP vs `tract` (Rust thuần) — op coverage, latency, kích thước?
- SQ5. Kích thước gói (DLL + model) và tác động NFR-021 (installer ≤ 150 MB chưa gồm model AI)?
- SQ6. Có crash/sai số do driver/fp16 trên iGPU cũ (RISK-005) không; cần blocklist không?

## 2. Phạm vi
- **Trong phạm vi:**
  - Nhánh `spike/f03-ai-runtime` (không merge `main`).
  - Tải model TFLite **chính thức** (Google AI Edge/MediaPipe): `face_landmarker.task` (gói gồm face detector + face landmarks [+ blendshapes, không dùng]) và `selfie_multiclass_256x256.tflite`; ghi sha256 + nguồn.
  - Script chuyển đổi Python dev-only (`models/scripts/export_onnx.py`) TFLite→ONNX fp32 + fp16; script parity so với TFLite interpreter.
  - Harness Rust `spike-ai-bench`: tiền xử lý (letterbox/affine ROI), hậu xử lý (anchors + NMS BlazeFace, giải 478 landmark, argmax mask 6 lớp), backend: **O1** `ort`+DirectML, **O2** WinML, **O3** `ort` CPU EP, **O4** `tract`.
  - Chạy ma trận GPU (plan §2.3), WARP trên `windows-latest` (CI, không GPU), CPU-only.
  - Entry `models/models.lock.json` cho 2 model (`dev_only: true`, verdict theo `02_AI_MODEL_LICENSE_MATRIX`).
  - Ma trận quyết định, báo cáo, ADR-013 (đề xuất).
- **Ngoài phạm vi (Out of scope):**
  - Chất lượng mask da trên người Á (≥ 90% IoU 200 ảnh — BLK-008 §8.4 điều 2) → SPEC-M04; spike chỉ đo **tương đương TFLite**, không đo độ đúng so với nhãn người.
  - Guided-filter upsample mask, polygon mắt/môi, skin mask cổ điển (SPEC-M04).
  - ModelRegistry/Downloader/VramBudgeter sản phẩm (SPEC-M02); worker process cách ly (IMP-AI-013).
  - Model khác (LaMa, NAFNet, SAM, BiSeNet — BiSeNet bị cấm theo BLK-008 §8.3).
  - Quantization int8 (IMP-AI-011) — chỉ fp32/fp16.
  - Phân phối model trong installer/CDN (SPEC-M02/D01).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-F03-01 | Ubiquitous | Spike SHALL được time-box 3 ngày trên nhánh `spike/f03-ai-runtime`, không merge vào `main`, kết thúc bằng báo cáo + ma trận quyết định + bản nháp ADR. | Constitution 13.1 |
| REQ-F03-02 | Ubiquitous | Chỉ model TFLite tải từ nguồn chính thức MediaPipe/Google AI Edge SHALL được dùng; mỗi file SHALL có entry trong `models/models.lock.json` (3 license, sha256, nguồn, `dev_only: true`) trước khi chạy trong harness. | Constitution 8.3, PROJECT_BRIEF v0.2, NFR-045 |
| REQ-F03-03 | Event | WHEN script chuyển đổi chạy, hệ thống SHALL xuất ONNX fp32 và fp16 (opset ≥ 17) cho Face Detector, Face Landmarks, Selfie Multiclass, ghi công cụ + phiên bản + lệnh vào `files[].conversion`, và báo mọi op tùy biến/không hỗ trợ. | ADR-006, IMP-AI-005 |
| REQ-F03-04 | Event | WHEN script parity chạy trên bộ ảnh parity (plan §2.4), hệ thống SHALL so ONNX với TFLite interpreter và báo: landmark NME (chuẩn hóa theo khoảng cách hai mắt, IOD), mask IoU theo lớp, sai khác max-abs đầu ra thô. | SQ1 |
| REQ-F03-05 | Event | WHEN harness chạy một backend trên một máy, hệ thống SHALL đo: thời gian tạo session (cold), suy luận đầu tiên, suy luận ấm p50/p95 (≥ 100 lần), VRAM tăng thêm (DXGI), RAM tăng thêm, số node gán cho từng EP, và xuất JSON theo `contracts/ai-bench-result.schema.json`. | NFR-011, NFR-018 |
| REQ-F03-06 | Unwanted | IF tạo session với EP GPU thất bại hoặc suy luận GPU lỗi/cho NaN, THEN harness SHALL ghi lỗi, tự chạy lại bằng CPU EP và đánh dấu kết quả `fallback: true` (không crash tiến trình). | ADR-006, RISK-005, Constitution 12.1 |
| REQ-F03-07 | Event | WHEN chạy backend O2 (WinML), harness SHALL ghi phiên bản Windows/Windows App SDK yêu cầu, cách gọi từ Rust (crate `windows`/WinRT hay C API), EP thực tế được chọn, và kết quả có/không trên Windows 10 22H2 và Windows 11. | PROJECT_BRIEF v0.2, NFR-022 |
| REQ-F03-08 | Event | WHEN chạy backend O4 (`tract`), harness SHALL báo op không hỗ trợ (nếu có) và latency CPU so với O3 trên cùng máy. | BOM §16 #7 (fallback) |
| REQ-F03-09 | Ubiquitous | Harness SHALL chạy hoàn toàn offline (không gọi mạng lúc suy luận) và không ghi ảnh/khuôn mặt/landmark ra ngoài thư mục kết quả cục bộ; báo cáo chỉ chứa tên file, không đường dẫn đầy đủ. | Constitution 1, NFR-046, NFR-049 |
| REQ-F03-10 | Event | WHEN tổng hợp, báo cáo SHALL liệt kê kích thước từng thành phần phân phối (onnxruntime.dll, DirectML.dll, WinML phụ thuộc, model fp32/fp16) và tổng so với NFR-021. | NFR-021 |
| REQ-F03-11 | Event | WHEN hết time-box, nhóm SHALL điền ma trận quyết định theo luật plan §2.6 và đề xuất backend mặc định + thứ tự fallback; IF không backend GPU nào đạt cổng trên Tier B, THEN SHALL báo PM/TL trong ngày và đề xuất giảm phạm vi AI 1.0 (CPU-only cho Track A) hoặc thay model. | RISK-005, NFR-011 |
| REQ-F03-12 | State | WHILE chạy trên `windows-latest` (không GPU), harness SHALL chạy DirectML trên adapter WARP (nếu khả dụng) và CPU, dùng làm smoke test CI chứ không dùng số đo cho quyết định hiệu năng. | ADR-009, IMP-AI-001 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-F03-01** (REQ-F03-01, REQ-F03-11)
  - Given spike bắt đầu D3, When hết D5, Then có `report.md`, ma trận quyết định có điểm, ADR-013 (đề xuất) nháp với backend mặc định + thứ tự fallback; SQ1–SQ6 có câu trả lời; không commit spike nào trong `main`.
  - Kiểm chứng: TC-INT-SPKAI-001
- **AC-F03-02** (REQ-F03-02)
  - Given `models/models.lock.json` trên nhánh spike, When `cargo run -p speclint -- models --profile dev`, Then 2 entry (`mediapipe-face-landmarker`, `mediapipe-selfie-multiclass-256`) hợp lệ schema SPEC-F00, `dev_only: true`, `ship: false`, sha256 khớp file thực.
  - Kiểm chứng: TC-INT-SPKAI-002
- **AC-F03-03** (REQ-F03-03)
  - Given TFLite chính thức, When `python -I models/scripts/export_onnx.py --all --fp16`, Then sinh 6 file ONNX (3 model × fp32/fp16) chạy được `onnx.checker`, hoặc báo cụ thể op không chuyển được + cách xử lý (ví dụ phân rã op tùy biến) kèm thời gian đã dùng.
  - Kiểm chứng: TC-INT-SPKAI-003
- **AC-F03-04** (REQ-F03-04)
  - Given bộ parity (plan §2.4), When so ONNX fp32 với TFLite, Then landmark NME ≤ 0,5% IOD (trung bình) và mask IoU ≥ 0,98 mỗi lớp có diện tích ≥ 1% ảnh; ONNX fp16 so với fp32: NME ≤ 1,0% IOD, IoU ≥ 0,97. Không đạt → ghi rõ model/precision không đạt.
  - Kiểm chứng: TC-GOLD-SPKAI-001, TC-GOLD-SPKAI-002
- **AC-F03-05** (REQ-F03-05)
  - Given mỗi máy trong ma trận tối thiểu (M-I Intel iGPU, M-B GTX 1650, M-A RTX 3060), When chạy O1 và O3 cho cả 3 model ở fp32 và fp16, Then JSON hợp lệ schema có đủ cold/first/p50/p95/VRAM/RAM/node-assignment cho mỗi ô.
  - Kiểm chứng: TC-PERF-SPKAI-001, TC-UNIT-SPKAI-001
- **AC-F03-06** (REQ-F03-06)
  - Given biến `SPIKE_FORCE_GPU_FAIL=1` (giả lập lỗi tạo session DML) và một máy cho NaN (nếu gặp), When chạy, Then kết quả có `fallback: true`, đầu ra CPU đúng (parity), tiến trình không crash.
  - Kiểm chứng: TC-INT-SPKAI-004
- **AC-F03-07** (REQ-F03-07)
  - Given 1 máy Windows 11 và 1 máy Windows 10 22H2, When thử O2 trong ≤ 0,5 ngày, Then báo cáo trả lời: gọi được từ Rust (có/không, cách), chạy trên Win10 22H2 (có/không), EP thực tế, latency nếu chạy được; nếu không kết luận trong time-box → ghi "không kết luận" + bước tiếp theo.
  - Kiểm chứng: TC-INT-SPKAI-005
- **AC-F03-08** (REQ-F03-08)
  - Given máy M-B, When chạy O4 cho 3 model fp32, Then báo op không hỗ trợ hoặc latency p50/p95 và tỉ lệ so với O3.
  - Kiểm chứng: TC-PERF-SPKAI-002
- **AC-F03-09** (REQ-F03-09)
  - Given chặn mạng (firewall rule hoặc tắt adapter), When chạy toàn bộ harness, Then kết quả giống khi có mạng; thư mục kết quả không chứa ảnh khuôn mặt cắt (chỉ số liệu + ảnh overlay tùy chọn trong thư mục cục bộ bị `.gitignore`).
  - Kiểm chứng: TC-INT-SPKAI-006
- **AC-F03-10** (REQ-F03-10)
  - Given artifact đóng gói thử, When đo, Then bảng kích thước DLL/model và tổng so với 150 MB (NFR-021) có trong báo cáo.
  - Kiểm chứng: TC-PERF-SPKAI-003
- **AC-F03-11** (REQ-F03-12)
  - Given workflow `spike-ai.yml` trên `windows-latest`, When chạy, Then O1-on-WARP (nếu adapter WARP được DirectML chấp nhận) và O3 chạy 3 model, parity đạt AC-F03-04, thời gian ghi nhận nhưng gắn nhãn `ci-smoke`.
  - Kiểm chứng: TC-INT-SPKAI-007

## 5. Ngân sách phi chức năng
Ngưỡng dưới đây là **đề xuất cho Track A** (spec Q5) suy ra từ NFR-011 (AI mask < 2 s/ảnh 24MP Tier B DML; < 8 s CPU) — face pipeline chỉ là một phần của ngân sách đó.
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Face pipeline (detector + landmarks, 1 mặt) ấm p95, Tier B, GPU | ≤ 30 ms | harness, 100 lần | TC-PERF-SPKAI-001 |
| Face pipeline ấm p95, CPU (M-B CPU) | ≤ 120 ms | như trên | TC-PERF-SPKAI-001 |
| Selfie Multiclass 256² ấm p95, Tier B, GPU | ≤ 25 ms | như trên | TC-PERF-SPKAI-001 |
| Selfie Multiclass 256² ấm p95, CPU | ≤ 100 ms | như trên | TC-PERF-SPKAI-001 |
| Tạo session (cold) mỗi model, Tier B | ≤ 1,5 s | `Instant` | TC-PERF-SPKAI-001 |
| VRAM tăng thêm (3 model resident) | ≤ 300 MB (trong ngân sách NFR-018 1,5 GB) | DXGI `QueryVideoMemoryInfo` | TC-PERF-SPKAI-001 |
| RAM tăng thêm (3 model, CPU EP) | ≤ 250 MB | working set | TC-PERF-SPKAI-001 |
| Kích thước runtime DLL (ORT + DML) | ghi nhận; tổng installer ≤ 150 MB (NFR-021) | file size | TC-PERF-SPKAI-003 |
| Tương đương TFLite (fp32) | NME ≤ 0,5% IOD; IoU ≥ 0,98 | parity | TC-GOLD-SPKAI-001 |
| Tương đương fp16 vs fp32 | NME ≤ 1,0% IOD; IoU ≥ 0,97 | parity | TC-GOLD-SPKAI-002 |
| Ổn định | 0 crash; NaN → fallback | harness | TC-INT-SPKAI-004 |

## 6. UX, i18n, tooltip, hướng dẫn
- Không UI sản phẩm. Kết quả ảnh hưởng UX sau này: thông điệp "Đang dùng CPU (chậm hơn)" khi fallback, dialog tải model (SPEC-M02) — chỉ ghi khuyến nghị.
- Rào chắn thẩm mỹ: n/a (chưa có retouch). Đa dạng màu da (Constitution 7.4): bộ parity SHALL gồm ảnh đa tông da để phát hiện sai khác do chuyển đổi (không đánh giá độ đúng).
- A11y: n/a.

## 7. Dữ liệu & hợp đồng
- `contracts/inference-backend.md` — bản nháp trait `InferenceBackend` + thứ tự EP/fallback + tiền/hậu xử lý MediaPipe (I/O tensor).
- `contracts/ai-bench-result.schema.json` — kết quả benchmark.
- `contracts/models.lock.f03.json` — entry đề xuất cho 2 model (theo `SPEC-F00/contracts/models.lock.schema.json`).
- `contracts/ci/spike-ai.yml` — workflow CI smoke (WARP/CPU).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: SPEC-F00 (schema `models.lock.json` + speclint `models` — có thể dùng bản contract nếu T-F00-13 chưa xong); BLK-007 (máy GPU); Legal về EULA tái phân phối DirectML (OSS catalog §7 "?").
- Rủi ro: MediaPipe TFLite dùng op tùy biến (một số model selfie dùng `Convolution2DTransposeBias`) → tf2onnx thất bại; pipeline MediaPipe (anchors, ROI xoay) phải tự hiện thực → sai lệch; `ort` 2.0 vẫn RC (ghim chính xác); WinML có thể yêu cầu Windows 11/phiên bản Windows App SDK cụ thể; DirectML bảo trì; fp16 sai số trên iGPU cũ; dataset huấn luyện MediaPipe không công bố (YELLOW).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q1 — ADR-006 (Accepted) chỉ nêu DirectML + CPU; PROJECT_BRIEF v0.2 yêu cầu đánh giá WinML và tract. Đề xuất: kết quả ghi vào **ADR-013 (đề xuất)** supersede/cập nhật ADR-006 (không sửa lặng ADR đã Accepted). — Tech Lead — D5 Sprint 0 → **Chốt 2026-12-17:** Kết quả ghi vào ADR-013 (Accepted, điều kiện đo DirectML); không sửa lặng ADR-006.
- [x] Q2 — `04_AI_SUBSYSTEM.md` §2 (registry mẫu `face-parsing-bisenet-r18`), `02_DEV_ENV_WSL.md` §10 (`fetch.sh face-parsing-bisenet-r18`), IMP-AI-006 (BiSeNet) và PROJECT_BRIEF dòng Tech stack ("Models: BiSeNet") mâu thuẫn BLK-008 §8.3 (cấm weights BiSeNet CelebAMask-HQ) và v0.2 (Track A MediaPipe). Cần cập nhật các doc này. — AI Eng + Tech Lead — Sprint 0 → **Chốt 2026-12-17:** Cập nhật các doc nhắc BiSeNet theo BLK-008 §8.3 / Track A MediaPipe (xem Follow-ups).
- [x] Q3 — Phiên bản ONNX Runtime: `01_CI_CD.md` ghim `ORT_VERSION 1.20.1`, `04_AI_SUBSYSTEM` ghi "ORT 1.20+", trong khi `ort` 2.0.0-rc.15 (BOM) có thể yêu cầu ORT mới hơn. Spike ghi phiên bản ORT tương thích thực tế với `ort` đã ghim. — AI Eng — D4 Sprint 0 → **Chốt 2026-12-17:** Dùng `ort =2.0.0-rc.15` + `api-24` + ORT 1.24.4 (DEC-008); sửa `01_CI_CD` và `04_AI_SUBSYSTEM`.
- [x] Q4 — Legal: điều khoản tái phân phối `DirectML.dll` (gói NuGet Microsoft.AI.DirectML) và (nếu chọn) WinML/Windows App SDK runtime. — Legal — trước SPEC-M02 Approved → **Chốt 2026-12-17:** Mặc định phân phối `DirectML.dll` trong ứng dụng theo EULA §1a; không dùng WinML ở MVP. Legal xác nhận trước M02 Approved.
- [x] Q5 — Ngưỡng §5 (30/120/25/100 ms, VRAM 300 MB, parity NME/IoU) là đề xuất; AI Eng + Imaging xác nhận. — AI Eng + IMG — D3 Sprint 0 → **Chốt 2026-12-17:** Giữ ngưỡng §5 làm mặc định; khóa sau khi có số Tier B thật.
- [x] Q6 — Xác nhận bằng văn bản license weights Selfie Multiclass (issue #6425 chưa trả lời riêng); nếu không có trước M-Beta → Selfie Segmenter 2 lớp (BLK-008 §8.4). Spike vẫn chạy với `dev_only`. — Legal + PO — trước M-Beta → **Chốt 2026-12-17:** Giữ `ship:false`, `dev_only:true`; mặc định lùi Selfie Segmenter 2 lớp (BLK-008 §8.4) nếu chưa có xác nhận văn bản trước M-Beta.
- [x] Q7 — Công cụ chuyển đổi (tf2onnx hoặc tương đương), `tflite-runtime`/TensorFlow (reference), `onnx`, `onnxconverter-common` (fp16), `tract` và crate `windows` (WinRT) chưa có trong BOM (trừ tract) → license gate dev-only; tooling Python chạy trong venv riêng, không phân phối. — AI Eng — D3 Sprint 0 → **Chốt 2026-12-17:** Công cụ chuyển đổi/reference dev-only (venv riêng, không phân phối) qua license gate; không sửa `deny.toml`.
- [x] Q8 — BLK-007: máy M-I (Intel iGPU), M-B (GTX 1650), M-A (RTX 3060), AMD (tùy chọn), 1 máy Windows 10 22H2. — PM — D2 Sprint 0 → **Chốt 2026-12-17:** PM cấp M-I, M-B, M-A, 1 máy Windows 10 22H2 (AMD tùy chọn) trước D2 Sprint 0; đo DirectML chạy trên các máy này.
