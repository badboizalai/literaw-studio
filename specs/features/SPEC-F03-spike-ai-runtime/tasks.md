---
id: TASKS-F03
spec: SPEC-F03
status: Draft
---
# Tasks — SPEC-F03 (Spike, time-box 3 ngày)

Mọi task trong `spikes/f03-ai-runtime/` trên `main` (CHG-014). Routing theo SDD §7.2: chuyển đổi model/hậu xử lý/FFI runtime = Sonnet high (Opus nếu fail 2 lần); tổng hợp số = Haiku; quyết định & ADR = Opus high; chạy máy thật, license = human. **DoD chung:** không `unwrap` ngoài test; `// SAFETY:` cho `unsafe` (COM/WinRT/DXGI); không ghi ảnh khuôn mặt ra ngoài thư mục kết quả cục bộ (`.gitignore`); Python chạy `python -I` trong venv riêng; số đo ghi `verification.md`.

```mermaid
flowchart LR
  01-->02-->03-->04
  03-->05
  03-->06
  04 & 05 & 06-->07-->08
```

## T-F03-01 — Tải model chính thức, entry `models.lock.json`, venv công cụ, bộ ảnh parity
- **Refs:** REQ-F03-02, REQ-F03-09, AC-F03-02, NFR-045, BLK-008
- **Depends:** —
- **Files (phạm vi được sửa):** `models/models.lock.json` (2 entry từ `contracts/models.lock.f03.json`, điền sha256/size), `models/LICENSES/mediapipe-*/{LICENSE,NOTICE}`, `spikes/ai-bench/requirements.txt` (ghim phiên bản), `testdata/spike-f03/MANIFEST.json`, `.gitignore`
- **Mô tả:** Tải `face_landmarker.task` + `selfie_multiclass_256x256.tflite` từ nguồn chính thức MediaPipe/Google AI Edge (không mirror — 02_AI_MODEL_LICENSE_MATRIX §2); tính sha256. Xác minh license công cụ Python (tf2onnx/LiteRT/onnx/onnxconverter-common) → ghi vào báo cáo (spec Q7). Chuẩn bị 60 ảnh parity có quyền (plan §2.4), MANIFEST ghi nguồn/đồng ý/nhóm tông da.
- **Routing:** model=haiku · effort=low · agent=test-writer (soạn manifest/lock) · human (AI Eng tải model, QA xác minh quyền ảnh)
- **Test trước:** TC-INT-SPKAI-002 (speclint `models` xanh với entry thật)
- **DoD:**
  - [ ] 2 entry hợp lệ schema SPEC-F00, `dev_only: true`
  - [ ] Ảnh parity: 100% có nguồn + quyền ghi trong MANIFEST; không commit ảnh khuôn mặt vào repo công khai
- **Trạng thái:** Done (Linux sandbox, 2026-12-16): 2 entry lock + sha256, venv tooling; ảnh parity = 1 ảnh NASA public domain (thiếu 60 ảnh đa tông da)
- **Chi phí agent (ghi sau):** —

## T-F03-02 — Chuyển đổi TFLite→ONNX (fp32/fp16) + parity script
- **Refs:** REQ-F03-03, REQ-F03-04, AC-F03-03, AC-F03-04, IMP-AI-005
- **Depends:** T-F03-01
- **Files (phạm vi được sửa):** `spikes/ai-bench/scripts/export_onnx.py`, `spikes/ai-bench/scripts/parity.py`, `spikes/ai-bench/scripts/extract_task.py` (giải nén `.task`), `testdata/spike-f03/reference/*.npz` (đầu ra TFLite tham chiếu, LFS nội bộ)
- **Mô tả:** Giải nén `.task` → `face_detector.tflite`, `face_landmarks_detector.tflite`; chuyển ONNX opset ≥ 17, kiểm `onnx.checker`; fp16 qua chuyển đổi float16 (giữ input/output fp32 nếu cần); xử lý op tùy biến (time-box 3 giờ/model, ghi cách làm); đọc metadata chuẩn hóa input và cập nhật bảng I/O trong `contracts/inference-backend.md` §3. Parity: NME/IOD, IoU/lớp, max-abs, theo nhóm tông da.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Python tooling) — Opus nếu fail 2 lần
- **Test trước:** TC-GOLD-SPKAI-001, TC-GOLD-SPKAI-002 (parity ngưỡng spec §5; viết hàm metric + test trên dữ liệu tổng hợp trước)
- **DoD:**
  - [ ] 6 file ONNX hoặc báo cáo op không chuyển được có bằng chứng
  - [ ] `files[].conversion` điền lệnh + phiên bản công cụ
- **Trạng thái:** Done: 6 ONNX + parity (8 biến thể); xem verification §2.1

## T-F03-03 — Harness Rust `spike-ai-bench`: pre/post-process chung + O3 (ORT CPU) + O1 (ORT DirectML)
- **Refs:** REQ-F03-05, REQ-F03-06, REQ-F03-09, AC-F03-05, AC-F03-06, AC-F03-09, IMP-AI-001
- **Depends:** T-F03-02
- **Files (phạm vi được sửa):** `spikes/ai-bench/**` (crate `spike-ai-bench`, `publish=false`), `spikes/ai-bench/scripts/fetch-ort.{ps1,sh}`
- **Mô tả:** Trait theo `contracts/inference-backend.md`; anchors 896 + NMS; ROI affine; giải landmark; argmax mask; thống kê pre/infer/post; `ort =2.0.0-rc.15` feature `directml` + `load-dynamic`; chọn adapter DXGI VRAM lớn nhất; đo VRAM qua DXGI `QueryVideoMemoryInfo` (crate `windows`); log gán node theo EP (ORT verbose/profiling); `SPIKE_FORCE_GPU_FAIL=1` + kiểm NaN → fallback CPU; subcommand `verify-lock` (sha256 vs lock). Xuất JSON theo `contracts/ai-bench-result.schema.json`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-SPKAI-001 (anchor generation so bảng tham chiếu; NMS; thống kê), TC-UNIT-SPKAI-002 (validator schema), TC-INT-SPKAI-004 (fallback)
- **DoD:**
  - [x] O3 chạy trên WSL + Windows; O1 chạy trên 1 máy Windows có GPU; parity khớp T-F03-02
  - [x] Chạy khi chặn mạng cho kết quả giống (TC-INT-SPKAI-006)
- **Trạng thái:** Done (PR #94) (Windows RTX 5070 Ti + AMD Radeon iGPU DirectML + Windows/WSL CPU đã đo, xem `verification.md` §2.3–2.4)

## T-F03-04 — Backend O4 `tract`
- **Refs:** REQ-F03-08, AC-F03-08
- **Depends:** T-F03-03
- **Files (phạm vi được sửa):** `spikes/ai-bench/src/backend/tract.rs`, `spikes/ai-bench/Cargo.toml`
- **Mô tả:** Nạp ONNX fp32 bằng `tract-onnx`; báo op không hỗ trợ; đo latency CPU so với O3 cùng số luồng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-PERF-SPKAI-002 (parity O4 vs O3 ≤ ngưỡng fp32)
- **DoD:**
  - [ ] Kết quả hoặc danh sách op thiếu cho cả 3 model
- **Trạng thái:** Done (Linux CPU): tract chạy 3 model fp32, parity y hệt, chậm hơn 1,8–2,8×

## T-F03-05 — Probe O2 WinML (time-box 0,5 ngày)
- **Refs:** REQ-F03-07, AC-F03-07, SQ3
- **Depends:** T-F03-03
- **Files (phạm vi được sửa):** `spikes/ai-bench/src/backend/winml.rs` (feature `winml`), `spikes/ai-bench/WINML_NOTES.md`
- **Mô tả:** Xác định đường gọi từ Rust (WinRT qua crate `windows` hoặc C API của Windows ML/Windows App SDK), yêu cầu OS/SDK, cách EP được chọn/tải; chạy 1 model (selfie) trên Win11 và Win10 22H2. Hết 0,5 ngày → ghi "không kết luận" + đề xuất bước tiếp.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust; review Opus (rủi ro nền tảng)
- **Test trước:** TC-INT-SPKAI-005
- **DoD:**
  - [x] 3 câu trả lời (gọi được từ Rust? chạy Win10 22H2? EP thực tế) có bằng chứng
- **Trạng thái:** Done (PR #99) (Win11 26H2 RTX 5070 Ti + AMD iGPU + CPU đã đo thật qua `backend/winml.rs` & `WINML_NOTES.md`; Win10 22H2 chưa có máy / BLK-007)

## T-F03-06 — Workflow CI smoke (WARP + CPU) + đo kích thước gói
- **Refs:** REQ-F03-10, REQ-F03-12, AC-F03-10, AC-F03-11
- **Depends:** T-F03-03
- **Files (phạm vi được sửa):** `.github/workflows/spike-ai.yml` (từ `contracts/ci/spike-ai.yml`), `spikes/ai-bench/scripts/package-size.ps1`
- **Mô tả:** Cache model theo hash lock; tải ORT DirectML + DirectML DLL từ NuGet, pin sha256; chạy O1-WARP (ghi nếu DML từ chối WARP) + O3; đo kích thước `onnxruntime.dll`, `DirectML.dll`, model fp32/fp16.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SPKAI-007, TC-PERF-SPKAI-003
- **DoD:**
  - [x] Workflow xanh trên nhánh spike, artifact JSON gắn `ci-smoke`
- **Trạng thái:** Done (PR #101) (`.github/workflows/spike-ai.yml` cổng `TC-INT-SPKAI-007` + `TC-PERF-SPKAI-003`, WARP + CPU + force-fail, artifact `ci-smoke`; `package-size.ps1` đã kiểm chứng trên Windows thật: 35 877 968 B = 23,92% ngân sách 150 MB NFR-021)

## T-F03-07 — Chạy ma trận GPU (M-I, M-B, M-A, M-10, M-R nếu có) + tổng hợp
- **Refs:** REQ-F03-05, AC-F03-05, BLK-007, RISK-005
- **Depends:** T-F03-04, T-F03-05, T-F03-06
- **Files (phạm vi được sửa):** `spikes/ai-bench/results/**/*.json`, `spikes/ai-bench/results/SUMMARY.md` (sinh)
- **Mô tả:** Theo plan §2.3 (10 warm-up + 100 ấm; 3 cold); ghi driver/OS/ORT/DML; ghi crash/NaN/fp16 bất thường theo máy (đề xuất blocklist). Script gộp JSON → bảng Markdown.
- **Routing:** model=human (AI Eng + QA chạy máy) · tổng hợp: model=haiku · effort=low · agent=test-writer
- **Test trước:** —
- **DoD:**
  - [x] Ma trận tối thiểu (M-I, M-B, M-A, M-10, CI) đủ ô hoặc ghi lý do thiếu
- **Trạng thái:** Done (PR #117) (một host Windows RTX 5070 Ti + AMD iGPU làm proxy M-A/M-R, O2 WinML đo lại; M-I/M-B/M-10 chưa đo do BLK-007 — xem `results/SUMMARY.md`)

## T-F03-08 — Ma trận quyết định, báo cáo, ADR-013 (đề xuất), cập nhật RISK-005/BLK-008
- **Refs:** REQ-F03-01, REQ-F03-11, AC-F03-01
- **Depends:** T-F03-07
- **Files (phạm vi được sửa):** `specs/features/SPEC-F03-spike-ai-runtime/{verification.md,report.md}`, `specs/features/SPEC-F03-spike-ai-runtime/contracts/inference-backend.md`, `docs/04-architecture/adr/ADR-013-ai-inference-backend.md` (status `proposed`, MADR), `docs/01-pm/05_RISK_BLOCKER_REGISTER.md` (RISK-005, BLK-008)
- **Mô tả:** Áp luật plan §2.6; trả lời SQ1–SQ6; nêu backend mặc định, thứ tự fallback, precision mặc định theo tier, blocklist driver đề xuất, phiên bản ORT/DML ghim, kết luận WinML; liệt kê doc cần sửa (spec Q2).
- **Routing:** model=opus · effort=high · agent=spec-writer; duyệt: Tech Lead + AI Eng (human), Legal cho phần license
- **Test trước:** —
- **DoD:**
  - [x] Mọi ô Gate có số hoặc "không kết luận" + lý do
  - [x] PR tài liệu vào `main` không chứa mã spike/model/ảnh
- **Trạng thái:** Done (PR #169) (`report.md` ma trận có điểm O1 360 / O2 320 / O3 425 / O4 395; ADR-013 cập nhật số đo; Gate GPU M-I/M-B/M-A/M-10 KKL do BLK-007 → mặc định O3 CPU fp32 tới V-Q8)
