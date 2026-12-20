# ADR-013 (đề xuất) — AI inference backend: ORT+DirectML mặc định, ORT CPU fallback, tract tùy chọn, WinML qua feature flag
- **Chủ sở hữu:** Tech Lead + AI Eng | **Ngày:** 2026-12-16 | **Status:** **Accepted (có điều kiện) 2026-12-17** — dựa trên spike SPEC-F03 (nhánh `spike/f03-ai-runtime`); CPU + fallback GPU→CPU đã chứng minh; **điều kiện: đo DirectML trên Windows có GPU (F03 `--features directml`) trước khi bật mặc định**
- **Cập nhật / supersede một phần:** [ADR-006](ADR-006-onnx-runtime-directml.md) (không sửa ADR-006; ADR này chỉ bổ sung khi được Accepted)
- **Số hiệu:** F03 → ADR-013 theo DEC-003 và `specs/README.md` (ADR-011 = F01 LibRaw, ADR-012 = F02 preview sink (Accepted 2026-12-19, CHG-0024)). Đã xác nhận khi tích hợp vào main (2026-12-16).
- **Bằng chứng:** `specs/features/SPEC-F03-spike-ai-runtime/report.md` (ma trận quyết định có điểm, T-F03-08), `verification.md`, `spikes/ai-bench/results/{win-host,wsl-cpu}/*.json` + `SUMMARY.md`, `spikes/ai-bench/WINML_NOTES.md`, `models/models.lock.json`
- **Liên quan:** DEC-004, DEC-008, DEC-033, DEC-035; RISK-005; BLK-008; SPEC-M02/M03/M04

> **Chốt 2026-12-17 (Q-F03-04/06, DEC-052):** phân phối `DirectML.dll` trong ứng dụng theo EULA §1a (Legal xác nhận trước M02 Approved); **không dùng WinML ở MVP**; **CPU fp32 là mặc định** cho tới khi DirectML qua gate parity trên GPU thật; weights Selfie Multiclass giữ `ship:false`, lùi Selfie Segmenter 2 lớp nếu chưa có xác nhận văn bản trước M-Beta.

## Context
ADR-006 chọn ORT + DirectML (crate `ort`) với CPU fallback; PROJECT_BRIEF v0.2 báo DirectML ở chế độ bảo trì và yêu cầu đánh giá WinML, `tract`, và Track A (MediaPipe Face Landmarker + Selfie Multiclass). Spike đã đo: chuyển TFLite→ONNX + parity, ORT CPU và tract (Linux, CI), **O1 DirectML và O2 WinML trên Windows 11 26H2 thật** (RTX 5070 Ti dGPU + AMD Radeon iGPU), fallback GPU→CPU (force-fail, WARP), VRAM DXGI, kích thước gói. **Chưa đo** (BLK-007): M-I Intel iGPU, M-B GTX 1650 (Tier B), M-A RTX 3060, M-10 Windows 10 22H2. Điểm ma trận (report §2): O1 360 · O2 320 · O3 425 · O4 395 / 500.

## Decision (đề xuất)
1. **Ứng viên mặc định GPU: O1 `ort` + DirectML EP, fp32**, qua trait `InferenceBackend` (không đổi so với ADR-006) — điểm GPU cao nhất (360) nhưng 3 Gate plan §2.6 còn **KKL** (M-I/M-B/M-A/M-10 chưa đo). Đo được: 0 node rơi CPU, p95 RTX face 3,08 / selfie 2,30 ms, AMD iGPU 10,57 / 45,72 ms, 0 crash/NaN. Tới khi V-Q8 xong, mặc định sản phẩm = O3 CPU fp32 (DEC-052).
2. **Fallback 1: O3 `ort` CPU EP, fp32** (cùng API, không runtime thêm). Đã đo: parity bit-gần-đúng (NME 6,7e-7 IOD) trên 3 CPU x86; face pipeline p95 9,0 ms (Ryzen 9950X3D 1 luồng) – 21,9 ms (CI EPYC); selfie p95 23,5–39,8 ms (Ryzen) nhưng 108–131 ms (Xeon WSL, CI EPYC) > 100 ms → selfie CPU chạy nền.
3. **Fallback 2 (tùy chọn): O4 `tract`** — chạy đủ 3 model, parity y hệt ORT, ít RAM hơn (+91 vs +156 MB), không DLL; nhưng chậm 1,8–2,8× và không dùng được fp16 → *không* thay O3 (luật §2.6.1 cần ≥20% nhanh hơn). Giữ làm lựa chọn "không DLL/không dynamic loading" nếu cần.
4. **O2 WinML: không chọn cho 1.0; thử sau feature flag `winml` trên Windows 11** (luật §2.6.2, DEC-052): gọi được từ Rust (Path A WinRT `windows` 0.62; Path B `ort` nạp ORT 1.28.3 của WindowsAppRuntime 2.7.2) nhưng latency/VRAM/sai số trùng O1 vì GPU chạy chính DirectML bên dưới → không giảm rủi ro DirectML; Win10 22H2 chưa đo; EULA chưa duyệt. Path B là lối thoát khi cần ORT > 1.24.
5. **Cặp phiên bản (DEC-008):** `ort =2.0.0-rc.15` (`default-features = false`, features `std`, `load-dynamic`, **`api-24`**, + `directml` ở Windows) + **ONNX Runtime 1.24.4** cho cả CPU và DML (NuGet `Microsoft.ML.OnnxRuntime.DirectML` dừng ở 1.24.4; `Microsoft.AI.DirectML` 1.15.4). Đã kiểm 1.24.4 và 1.31.0 với `ort`+`api-24` trên Linux CPU; `api-31` (mặc định rc.15, ORT ≥ 1.31) sẽ không khớp bản DML nên không dùng. Nạp ORT bằng `load-dynamic` + sha256 pin (không `download-binaries`: host cdn.pyke.io không cần/không cho phép).
6. **Precision: fp32 mọi tier/EP.** CPU: fp16 chậm hơn 1,2–2,5× và lệch hơn. DirectML: fp16 trượt parity trên cả NVIDIA và AMD (selfie `others` IoU 0,9465 / 0,9396 < 0,97; detector logit max-abs 14,8 / 64,8) → chặn fp16 trên DML. Blocklist driver đề xuất: rỗng (NVIDIA `32.0.16.2124`, AMD `32.0.21045.35002` 0 crash/NaN); Intel iGPU chưa đo. WARP bị DML từ chối (`C0262002`) → xuống CPU.
7. **Mô hình:** `export_onnx.py` (tf2onnx 1.17.0, opset 17, batch ghim 1) → 3 model chuyển sạch, không op tùy biến. ONNX **không tái lập bit-bit** → lock ghim sha256 artifact đã chuyển; phân phối ONNX từ CDN, không chuyển lại trong CI để kiểm sha.
8. **Giữ `models.lock.json` `dev_only:true`, `ship:false`** cho cả hai model đến khi Legal xác nhận văn bản weights Selfie Multiclass (DEC-004, Q6) và giấy phép dữ liệu huấn luyện ("không công bố").

## Consequences
- (+) Một API `ort` cho CPU/GPU; CPU fallback đã chứng minh đúng và đủ nhanh cho face pipeline; chuyển đổi model không cần op riêng.
- (+) Runtime Windows ≈ 35,9 MB (ORT-DML 17,3 + DirectML 18,5), 24% ngân sách NFR-021.
- (−) DirectML bảo trì: NuGet ORT-DML ngừng ở 1.24.4 trong khi ORT chính là 1.32 → bị khóa ở ORT 1.24.x cho đường GPU; theo dõi WinML/EP mới, giữ trait.
- (−) Gate GPU trên máy bắt buộc (M-I, M-B Tier B, M-A, Win10 22H2) **chưa có số**; quyết định có thể đảo (luật §2.6.3: CPU-only cho Track A).
- (−) VRAM 3 model fp32 trên RTX +301,03 MB, vượt ngân sách 300 MB 1 MB (report §7 câu 2).
- (−) iGPU yếu có thể chậm hơn CPU (AMD 2-CU selfie DML 44 ms vs CPU 4 luồng 22 ms) → M02 chọn bằng đo warm-up.
- (−) Selfie CPU sát biên 100 ms → có thể cần model nhỏ hơn hoặc chạy nền.
- (−) Pre-processing Rust nhạy với bộ lọc resize: ảnh ngược sáng lệch ROI (NME đầu-cuối 11% IOD ở một biến thể) → M03 cần golden riêng.
- (−) Bộ parity mới 1 ảnh/1 tông da: không đủ cho Hiến chương 7.4.

## Alternatives đã cân nhắc
O2 WinML (Rust/WinRT chưa rõ, nặng tích hợp), O4 tract làm mặc định CPU (chậm), CUDA/OpenVINO (ngoài phạm vi, vendor lock — xem ADR-006).

## Việc phải làm trước Accepted
1. Chạy `spike-ai-bench --features directml` (và `winml-probe` trên Win10) trên M-I, M-B, M-A, M-10, điền verification §2.2–2.4 (V-Q8). ~~DXGI VRAM, chọn adapter, số node theo EP, CI `spike-ai.yml`~~ xong (T-F03-03/06).
2. ~~Probe WinML~~ xong trên Win11 26H2 (T-F03-05); còn Win10 22H2.
3. 60 ảnh parity đa tông da có giấy phép (BLK-008 §8.4); đo chênh NME giữa nhóm.
4. Legal: EULA DirectML/WinML, weights Selfie Multiclass, dataset.
5. Cập nhật các tài liệu mâu thuẫn (verification §6) qua CHG nếu spec đã Approved.
