---
id: VER-F03
spec: SPEC-F03
status: Draft            # Linux/CPU + Windows DirectML & O2 WinML (RTX 5070 Ti dGPU & AMD Radeon iGPU, Win11 26H2) đã đo; M-I/M-B/M-10 (Win10 22H2) CHƯA CHẠY
date: 2026-12-20
---
# Báo cáo kiểm chứng — SPEC-F03 (Spike AI runtime)

> **Phạm vi đã chạy:**
> - **Linux sandbox (2026-12-16):** Intel Xeon 2,1 GHz, 4 vCPU ảo, 15,7 GB, không GPU — O3 (ORT CPU) và O4 (tract).
> - **Windows host thật (2026-12-19, T-F03-03 & T-F03-05):** AMD Ryzen 9 9950X3D 16-Core, 31,1 GB RAM, Windows build `26300.10251 (26H2)`, **NVIDIA GeForce RTX 5070 Ti** (dGPU, 15 995 MB VRAM, driver `32.0.16.2124`) + **AMD Radeon(TM) Graphics** (iGPU, 485,8 MB VRAM, driver `32.0.21045.35002`), `ort =2.0.0-rc.15` (`directml`, `load-dynamic`, `api-24`), ORT DirectML `1.24.4` + `DirectML.dll` `1.15.4` (tải qua `fetch-ort.ps1`, khớp sha256), cùng **O2 WinML** inbox (`Windows.AI.MachineLearning.dll` 1.17 + `onnxruntime.dll` 1.17.1 + `DirectML.dll` 1.15.6) và **WindowsAppRuntime 2.7.2** (`Microsoft.Windows.AI.MachineLearning.dll` 2.5.103 + `onnxruntime.dll` 1.28.3 + `DirectML.dll` 1.15.4). Đã đo O1 DirectML, O2 WinML (dGPU/iGPU/CPU + fallback), O3 CPU (1t/4t), fallback `SPIKE_FORCE_GPU_FAIL=1`, WARP fallback, DXGI VRAM `QueryVideoMemoryInfo`, gán node theo EP (`nodes_per_provider`), `verify-lock`.
> **CHƯA CHẠY / CHƯA KIỂM:** máy ma trận Tier B/C/Win10 (M-I Intel iGPU, M-B GTX 1650, M-10 Windows 10 22H2 cho cả O1 và O2), bộ 60 ảnh đa tông da. Ô tương ứng ghi **CHƯA KIỂM**, không có số ước lượng.
> **Độ nhiễu (phần Linux sandbox):** VM dùng chung — cùng cấu hình lặp lại cho p50 lệch tới ±30–50%. Mọi số latency Linux là **tham khảo**, không dùng làm gate cho Tier B.
> Số liệu thô: `spikes/ai-bench/results/wsl-cpu/*.json` (24 bản ghi) và `spikes/ai-bench/results/win-host/*.json` (32 bản ghi) — toàn bộ 56 bản ghi hợp lệ `contracts/ai-bench-result.schema.json`.

## 0. Câu trả lời spike & quyết định
| Câu hỏi | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 Chuyển đổi + parity (fp32/fp16), op tùy biến | **Có.** tf2onnx 1.17.0 chuyển cả 3 model sang ONNX opset 17 ngay lần đầu (~5 s/model), **không có op tùy biến**, `onnx.checker` OK cho 6 file. Parity fp32 vs TFLite: NME ≤ 7,2e-7 IOD, IoU ≥ 0,99994; fp16: NME 0,044–0,051% IOD, IoU lớp ≥1% diện tích ≥ 0,978 — đạt ngưỡng AC-F03-04 trên **bộ nhỏ (1 ảnh × 8 biến thể)**; 60 ảnh đa tông da **chưa có** | §2.1, `parity_report.json` |
| SQ2 ORT+DML trên ma trận GPU | **Đạt trên 2 GPU Windows thật (RTX 5070 Ti dGPU + AMD Radeon iGPU); thiếu M-I/M-B/M-10.** Cả 3 model chạy 100% trên `DmlExecutionProvider` (**0 node rơi về CPU**; ORT DML gộp mỗi model thành 1 graph node DML). RTX 5070 Ti fp32: face pipeline p50/p95 **2,84 / 3,08 ms**, selfie **2,11 / 2,30 ms**, VRAM +**301,03 MB** (fp16: +206,15 MB). AMD Radeon iGPU (M-R) fp32: face pipeline **9,75 / 10,57 ms**, selfie **44,27 / 45,72 ms**, VRAM +**213,76 MB** (fp16: +123,42 MB). NuGet ORT-DirectML dừng ở 1.24.4 | §2.3, §2.4, `results/win-host/` |
| SQ3 WinML từ Rust; Win10 22H2 | **Đã kiểm trên Windows 11 26H2; Win10 22H2 CHƯA KIỂM (BLK-007).** **(1) Gọi từ Rust: CÓ** qua 2 đường: Path A — WinRT inbox `Windows.AI.MachineLearning` bằng crate `windows = "0.62"` (`AI_MachineLearning`, 0 B DLL ngoài, chạy đủ 3 model opset 17 trên Win11 26H2); Path B — nạp `onnxruntime.dll` 1.28.3 của `Microsoft.WindowsAppRuntime.2` 2.7.2 bằng `ort =2.0.0-rc.15` (`api-24`, chạy đủ 3 model DML 1/1/1 node). **(2) EP thực tế:** DirectML cho GPU (`DirectXHighPerformance`→RTX 5070 Ti, `DirectXMinPower`→AMD iGPU; xác minh bằng `GetModuleHandleW` nạp `System32\DirectML.dll` 1.15.6 + `onnxruntime.dll` 1.17.1) và CPU cho `Default`/`Cpu`; không có vendor EP nào được cài. **(3) Latency & VRAM:** Path A fp32 RTX selfie p50/p95 **2,45–2,47 / 2,54–2,57 ms** (O1: 2,11/2,30), face pipeline **2,78 / 2,97 ms**, VRAM +**301,03 MB** (trùng khít O1); AMD iGPU selfie **44,53–45,78 / 45,68–47,22 ms**. **(4) Win10 22H2:** chưa có máy; inbox WinML Win10 đóng băng opset cũ (rủi ro cao từ chối opset 17), còn Path B `.nuspec` ghi `≥ 18362` nhưng cần Legal duyệt EULA | `spikes/ai-bench/WINML_NOTES.md`, `spikes/ai-bench/src/backend/winml.rs`, §2.3 |
| SQ4 ORT CPU vs tract | tract **chạy đủ 3 model fp32, parity y hệt ORT** (không op thiếu) nhưng **chậm hơn 1,8–2,8×** (pipeline p50 29,7 vs 14,2–17,1 ms; selfie 218 vs 78–89 ms), ít RAM hơn (+91 vs +156 MB), không DLL ngoài; fp16 trên tract không dùng được (không xong sau >8 phút, ORT fp32 xong cả bộ trong ~40 s → đã kill) | §2.3, §2.4 |
| SQ5 Kích thước gói vs NFR-021 | Runtime Windows ORT-DML 1.24.4 + DirectML 1.15.4 = **35,9 MB** (24% của 150 MB); model fp16 10,6 MiB / fp32 20,8 MiB (không tính vào installer, tải lazy) | §2.5 |
| SQ6 Crash / fp16 sai / blocklist | **0 crash, 0 NaN trên cả RTX 5070 Ti và AMD Radeon iGPU** (fp32 và fp16). **Phát hiện quan trọng về fp16 DirectML:** trên cả 2 GPU, fp16 đẩy `face_detector` max-abs logit lên **14,80** (RTX 5070 Ti) và **64,80** (AMD iGPU), đồng thời kéo IoU lớp `others` của selfie xuống **0,9465** (RTX) / **0,9396** (AMD) **< 0,97** (không đạt AC-F03-04 cho lớp này); trong khi fp32 đạt IoU ≥ 0,99994 và NME ≤ 7,44e-7 IOD với latency RTX chỉ 2,30–3,08 ms ⇒ **mặc định fp32 trên DirectML**. Fallback hoạt động trên Windows thật: cả `SPIKE_FORCE_GPU_FAIL=1` và lỗi DirectML thật trên WARP (`C0262002`) đều tự rơi về `CPUExecutionProvider`, `fallback:true`, parity y hệt, 0 crash. M-I/M-B/M-10 chưa đo | §2.1, §2.3, §6 |
| **Quyết định (ĐỀ XUẤT, T-F03-08)** | Ma trận có điểm (`report.md` §2): **O1 360 · O2 320 · O3 425 · O4 395**/500. Ứng viên mặc định GPU **O1 ORT+DML fp32** — chưa qua đủ Gate (parity/Win10/latency Tier B = KKL do BLK-007) ⇒ mặc định sản phẩm **O3 ORT CPU fp32** tới khi V-Q8 xong (DEC-052) · fallback 1 **O3** · fallback 2 (tùy chọn) O4 · **fp32 mọi tier**, chặn fp16 trên DML · blocklist driver rỗng (2 GPU đã đo) · O2 WinML không dùng ở 1.0 · ghim `ort =2.0.0-rc.15` `api-24` + ORT 1.24.4 + DirectML 1.15.4 · luật §2.6: 1 (O1 ứng viên, O3 fallback), 2 (O2 sau flag Win11), 3/4 không kích hoạt | `report.md`, ADR-013 |

## 0b. Kết quả CI GitHub Actions (2026-12-16/17, run 49927213786; số liệu lấy từ log job)
Runner: `windows-latest` (không GPU) và `ubuntu-24.04` (AMD EPYC 7763). ORT 1.24.4 (NuGet DirectML), `ort =2.0.0-rc.15`. Ảnh parity: 8 biến thể ảnh NASA public-domain, so với tensor tham chiếu TFLite tạo trong CI.

| Runner | Backend | Model | Prec | Provider thực dùng | p50 / p95 (ms) | max_abs vs TFLite |
|---|---|---|---|---|---|---|
| Windows | O3 ORT CPU | face pipeline (detector+landmarks) | fp32 | CPU | 15,6 / 21,9 | 0,0103 / 0,00021 |
| Windows | O3 ORT CPU | selfie multiclass 256 | fp32 | CPU | 110,2 / 131,4 | 5,5e-5 |
| Windows | O1 ORT DirectML | cả 3 model | fp32 | **CPU (fallback)** | như O3 | như O3 |
| Windows | O1 ORT DirectML | face pipeline / selfie | fp16 | **CPU (fallback)** | 38,4 / 49,7 · 114,5 / 143,9 | **1,53** (detector) · 0,066 · 0,11 |
| Windows | O1 forcefail (`SPIKE_FORCE_GPU_FAIL=1`) | cả 3 | fp32 | CPU, `fallback=true` + lý do | như O3 | như O3 |
| Linux | O3 ORT CPU | face pipeline / selfie | fp32 | CPU | 11,7 / 12,0 · 107,5 / 134,4 | như trên |
| Linux | O4 tract | face pipeline / selfie | fp32 | tract | 22,4 / 23,1 · 171,4 / 175,8 | 0,0054 / 6,3e-5 |

Kết luận từ CI:
- **Fallback GPU→CPU trên Windows hoạt động** (REQ fallback): khi DirectML không khả dụng hoặc bị ép lỗi, phiên vẫn chạy trên CPU và kết quả ghi `fallback=true` + lý do. Parity fp32 trên Windows trùng Linux.
- **DirectML chưa được đo thật**: runner không có GPU và EP DirectML không nhận adapter WARP ⇒ mọi số "O1" là CPU. Hiệu năng/VRAM DirectML **vẫn KKL**, cần máy có GPU (Tier A/B/C) — giữ BLK trong §6.
- **fp16 trên CPU không dùng được**: chậm hơn fp32 (face 2,5×) và sai lệch lớn (detector max_abs 1,53). ⇒ fp16 chỉ cân nhắc trên DirectML sau khi đo parity trên GPU thật; mặc định fp32.
- **Selfie multiclass p95 ≈ 131–134 ms trên CPU** vượt mức 100 ms ⇒ trên CPU chạy ở chế độ nền/không tương tác (cache mask theo DEC-033), hoặc giảm độ phân giải đầu vào; ghi vào M04/M05.
- tract chậm hơn ORT 1,6–1,9× trên runner Linux; giữ làm dự phòng cuối (O4).
- Lỗi công cụ: trường `env.os` trong `bench.rs` cố định "linux" ⇒ JSON Windows ghi sai hệ điều hành (chỉ là nhãn; số đo đúng runner). Sửa trước khi đo trên máy thật.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-F03-01 | REQ-F03-01, 11 | TC-INT-SPKAI-001 | **Đạt (T-F03-08)**: `report.md` + ma trận có điểm (mọi ô Gate có số hoặc KKL + lý do), SQ1–SQ6 trả lời, ADR-013 có backend mặc định + thứ tự fallback; PR tài liệu không chứa mã spike/model/ảnh. Gate GPU trên M-I/M-B/M-A/M-10 vẫn KKL (BLK-007) | `report.md`, `docs/04-architecture/adr/ADR-013-ai-inference-backend.md` |
| AC-F03-02 | REQ-F03-02 | TC-INT-SPKAI-002 | **Đạt** (2 entry hợp lệ, `dev_only`, `ship:false`, sha256 khớp file thật; harness tự kiểm sha256 ONNX với lock) | `cargo run -p speclint -- models --profile dev` → 0 lỗi, 2 cảnh báo `MODEL_UNAPPROVED` (đúng dự kiến) |
| AC-F03-03 | REQ-F03-03 | TC-INT-SPKAI-003 | **Đạt** (6/6 ONNX, checker OK, không op tùy biến). Lệnh dùng `export_onnx.py --models-dir … --out … --all --fp16` (không có cờ `-I` trong script, chạy `python -I script`) | `models.lock.json` `files[].conversion` |
| AC-F03-04 | REQ-F03-04 | TC-GOLD-SPKAI-001/002 | **Một phần**: đạt trên 8 biến thể của 1 ảnh; thiếu 60 ảnh & nhóm tông da | §2.1 |
| AC-F03-05 | REQ-F03-05 | TC-PERF-SPKAI-001, TC-UNIT-SPKAI-001 | **Một phần (đã xong T-F03-03 Windows DML + CPU)**: O1 DML + O3 CPU trên Windows (RTX 5070 Ti dGPU + AMD Radeon iGPU) và O3 trên WSL đủ cold/first_run/p50/p95/VRAM (DXGI `QueryVideoMemoryInfo`)/RAM/node-assignment (`nodes_per_provider` qua ORT profiling) — 56/56 bản ghi hợp lệ schema. Thiếu máy M-I, M-B GTX 1650, M-10 (T-F03-07 / BLK-007) | `results/win-host/`, `results/wsl-cpu/` |
| AC-F03-06 | REQ-F03-06 | TC-INT-SPKAI-004 | **Đạt**: Windows thật `SPIKE_FORCE_GPU_FAIL=1` và lỗi DirectML thật trên WARP (`C0262002`) → `fallback:true`, tự rơi `CPUExecutionProvider`, parity y hệt, 0 crash; đường `AiError::NonFinite` → `FallbackSession` tự rơi CPU có unit test (`TC-INT-SPKAI-004`) xanh trên cả Linux và Windows | `results/win-host/O1-win-forcefail-fallback-fp32-t1.json`, `O1-win-warp-fp32-t1.json`, `backend.rs` |
| AC-F03-07 | REQ-F03-07 | TC-INT-SPKAI-005 | **Một phần (đã xong trên Win11 26H2; thiếu máy Win10 22H2 / BLK-007)**: trả lời có bằng chứng thực đo cho cả 3 câu hỏi (gọi từ Rust qua `windows` WinRT Path A + `ort` load-dynamic Path B; EP thực tế = DirectML/CPU xác minh qua LUID DXGI & `GetModuleHandleW`; đo đủ selfie + 3 model + fallback trên RTX 5070 Ti, AMD iGPU, CPU); Win10 22H2 ghi **CHƯA KIỂM** + lệnh kiểm tiếp | `spikes/ai-bench/WINML_NOTES.md`, `spikes/ai-bench/src/backend/winml.rs`, §2.3 |
| AC-F03-08 | REQ-F03-08 | TC-PERF-SPKAI-002 | **Đạt** (trên Linux CPU, không phải M-B) | §2.3 |
| AC-F03-09 | REQ-F03-09 | TC-INT-SPKAI-006 | **Đạt**: chạy trong sandbox không mạng trên WSL (O3 CPU) và trên Windows không gọi mạng lúc suy luận (`load-dynamic` DLL cục bộ + model cục bộ); 56 JSON chỉ chứa số liệu và tên biến thể, không đường dẫn đầy đủ, không ảnh khuôn mặt trong repo | `results/win-host/`, `results/wsl-cpu/` |
| AC-F03-10 | REQ-F03-10 | TC-PERF-SPKAI-003 | **Đạt (xác minh `fetch-ort.ps1` + `package-size.ps1` trên Windows thật)**: `onnxruntime.dll` 17 328 152 B, `onnxruntime_providers_shared.dll` 22 040 B, `DirectML.dll` 18 527 776 B (tổng 35 877 968 B = 34,216 MiB / 35,878 MB = 23,92% ngân sách 150 MB NFR-021, xuất JSON + cổng fail khi vượt ngân sách hoặc thiếu model) | §2.5, `spikes/ai-bench/scripts/package-size.ps1` |
| AC-F03-11 | REQ-F03-12 | TC-INT-SPKAI-007 | **Đạt**: workflow `.github/workflows/spike-ai.yml` (cache model theo hash lock, pin sha256 ORT-DML 1.24.4 + DirectML 1.15.4, chạy O3 CPU + O1-WARP + O1 force-fail trên `windows-latest` & O3/O4 trên `ubuntu-24.04`, kiểm cổng `label=ci-smoke` + parity fp32 + ghi nhận WARP fallback + đo kích thước gói); đã xanh trên nhánh spike (run 49927213786, §0b) và xác nhận cục bộ `SPIKE_DML_WARP=1` trên Windows build 26300 (`C0262002` → CPU) | `.github/workflows/spike-ai.yml`, `O1-win-warp-fp32-t1.json`, §0b |
| (unit) | — | TC-UNIT-SPKAI-001/002, TC-INT-SPKAI-004/005 | **Đạt 20/20 test** trên cả Linux và Windows (`--features "directml winml"`): anchor 896, NMS, decode, ROI, argmax/IoU, NME, percentile, schema validator (`TC-UNIT-SPKAI-002` kiểm 56/56 bản ghi JSON), fallback NaN→CPU (`TC-INT-SPKAI-004`), chọn adapter DXGI VRAM lớn nhất, `verify-lock`, parse profiling node EP, và O2 WinML WinRT probe + LUID DXGI match (`TC-INT-SPKAI-005`) | `cargo test --manifest-path spikes/ai-bench/Cargo.toml --features "directml winml"` |

## 2. Ngân sách & số đo
### 2.1 Chuyển đổi & parity
Ảnh: **1 ảnh chân dung NASA (public domain) × 8 biến thể** (orig, xoay ±30°, lật, ngược sáng gamma 2,2, tương phản thấp/sáng, cận mặt, mặt nhỏ trong khung rộng). Ảnh trong RAW CC0 của bộ test (10 file) **không có người**. Nguồn/giấy phép: `testdata/spike-f03/MANIFEST.json`. **Chỉ một tông da sáng → yêu cầu đa tông da (Hiến chương 7.4) và "chênh NME giữa nhóm" CHƯA ĐO.**
Tham chiếu = TFLite interpreter (TF 2.22.0). Pre-processing tham chiếu viết bằng Python (PIL); Rust harness có pre-processing riêng và được kiểm bằng cách nạp **cùng tensor đầu vào tham chiếu** (cô lập runtime).

| Model | ONNX fp32 OK | Op tùy biến / xử lý | fp32 vs TFLite | fp16 vs TFLite / fp32 | Đạt |
|---|---|---|---|---|---|
| face_detector (BlazeFace short-range, 128², 896 anchors) | ✔ (Conv, Relu, Add, Pad, MaxPool, Reshape, Concat, Transpose) | không | max-abs logit ≤ 1,0e-2; Δtâm box ≤ 3e-8 | max-abs ≤ 1,53 (thang logit); Δtâm box ≤ 1,5e-5 | ✔ (đo trên box, không đo AP) |
| face_landmarks (478×3, 256²) | ✔ (Conv, PRelu, Add, MaxPool, Pad, Sigmoid, Reshape) — batch `0` của tf2onnx phải ghim thành 1 | không | **NME 6,1–7,2e-7 IOD** (7/7 mặt), max-abs ≤ 2,3e-4 px | NME **4,4–5,1e-4 IOD** (0,05%); fp16↔fp32 như nhau | ✔ (≤0,5% / ≤1,0%) |
| selfie_multiclass_256 (softmax trong model) | ✔ (Conv, ConvTranspose, Resize, Softmax, ReduceSum, Mul…) | không (`ConvTranspose` chuyển thẳng, không cần phân rã) | IoU mọi lớp **≥ 0,99994**; max-abs ≤ 5,6e-5 | fp16↔fp32 IoU (lớp ≥1% diện tích): min **0,9785** (`others`, ảnh orig); mọi lớp lớn ≥ 0,993; lớp <1% diện tích có thể xuống 0,85 | ✔ ngưỡng 0,97 · ⚠ < 0,98 của DEC-033 cho lớp nhỏ |
Chi tiết khác:
- Detector: ảnh "mặt nhỏ trong khung rộng" (mặt ≈ 10% chiều ngang) → điểm 0,41 < 0,5 → **không phát hiện** (đúng với short-range, chỉ mặt lớn) — M03 cần crop/tile hoặc model full-range nếu cần mặt nhỏ.
- Pipeline Rust đầu-cuối (letterbox Triangle, ROI xoay 1,5×) so với landmark tham chiếu: NME **0,14–0,36%** IOD ở 6/7 biến thể; **ngược sáng (gamma 2,2) = 11,4%** — ROI lệch do box detector khác nhau khi ảnh tối; trung bình 1,8%. → Pre-processing phụ thuộc bộ lọc resize; M03 cần golden riêng + landmark refinement/ROI từ landmark (tracking mode) cho ảnh tối.
- Công cụ: tf2onnx 1.17.0 (Apache-2.0), onnx 1.23.2 (Apache-2.0), onnxconverter-common 1.16.0 (MIT), TensorFlow 2.22.0 (Apache-2.0; chỉ làm tham chiếu), onnxruntime-python 1.32.0 (MIT), Python 3.13.18. `tf.lite.Interpreter` đã deprecated → chuyển sang `ai-edge-litert` khi cần (chưa thử).
- **ONNX không tái lập bit-bit**: chuyển lại cùng TFLite từ đường dẫn khác cho sha256 khác (tên node/đường dẫn nhúng, kích thước lệch 11 byte). Lock ghim sha256 của *artifact đã chuyển*, CI phải chuyển ONNX lại rồi **không** kiểm sha ONNX (chỉ kiểm file upstream) hoặc phát hành ONNX từ CDN.

### 2.2 Máy đo
| Máy | CPU | RAM | GPU | VRAM | Driver | OS build | ORT / DML / WinML | Ghi chú |
|---|---|---|---|---|---|---|---|---|
| WIN-RTX5070TI (dGPU, index 0) | AMD Ryzen 9 9950X3D 16-Core | 31,1 GB | NVIDIA GeForce RTX 5070 Ti | 15 995 MB | `32.0.16.2124` | Windows 11 `26300.10251 (26H2)` | ORT-DML 1.24.4 + DirectML 1.15.4 · WinML inbox 1.17 (ORT 1.17.1 + DML 1.15.6) · WindowsAppRuntime 2.7.2 (ORT 1.28.3) | Chọn mặc định (VRAM lớn nhất, LUID `0x0000000000013d7f`) |
| M-R (AMD iGPU, index 1) | AMD Ryzen 9 9950X3D 16-Core | 31,1 GB | AMD Radeon(TM) Graphics (2 CU) | 485,8 MB | `32.0.21045.35002` | Windows 11 `26300.10251 (26H2)` | ORT-DML 1.24.4 + DirectML 1.15.4 · WinML inbox 1.17 (`DirectXMinPower`) | Chọn qua `--device 1` / `DirectXMinPower` (LUID `0x0000000000017171`) |
| WSL (sandbox) | Intel Xeon 2,10 GHz (AVX-512, 4 vCPU ảo) | 15,7 GB | không | — | — | Linux 6.18.44 | ORT 1.24.4 (commit 2d924974ef) và 1.31.0 · `ort =2.0.0-rc.15` feature `api-24` · tract 0.23.11 | VM nhiễu |
| M-A proxy: RTX 5070 Ti (`WIN-RTX5070TI`, Win11 26H2) | Đo lại O2 WinML fp32/fp16 ở T-F03-07 (`results/win-host/O2-rtx5070ti-winml-*.json`); không phải RTX 3060 | | | | | | | Xem `results/SUMMARY.md` |
| M-I, M-B, M-A (RTX 3060), M-10 | **CHƯA KIỂM** | | | | | | | BLK-007 (T-F03-07) |
| CI | AMD EPYC 7763 (`windows-latest` / `ubuntu-24.04`) | — | WARP (bị DML từ chối) | — | — | GitHub Actions | ORT-DML 1.24.4 | Run 49927213786 (§0b) |

### 2.3 Latency ấm p50/p95 (ms) — 100 lần sau 10 khởi động, ORT 1.24.4; [session_create 3 lần]
Pipeline = detector + landmark, 1 mặt, gồm pre (letterbox, warp ROI) + infer + post (decode/NMS ≈ 0,01 ms).
| Máy | Backend | Prec | Luồng | Face pipeline | pre / infer | Selfie 256² | Session tạo (ms) det / lm / selfie | Nodes EP (det/lm/sel) | VRAM Δ / RAM Δ (MB) | Fallback |
|---|---|---|---|---|---|---|---|---|---|---|
| WIN-RTX5070TI | **O1 ORT DirectML** | **fp32** | 1 | **2,84 / 3,08** | 1,66 / 1,14 | **2,11 / 2,30** | 1365–330 / 445–180 / 705–158 | **DML 1 / 1 / 1 (0 CPU)** | **+301,03 / +423,1** | không |
| WIN-RTX5070TI | **O1 ORT DirectML** | **fp16** | 1 | **2,83 / 3,33** | 1,58 / 1,24 | **1,43 / 1,58** | 633–324 / 444–224 / 459–178 | **DML 1 / 1 / 1 (0 CPU)** | **+206,15 / +411,8** | không |
| M-R (AMD iGPU) | **O1 ORT DirectML** | **fp32** | 1 | **9,75 / 10,57** | 1,62 / 8,12 | **44,27 / 45,72** | 896–64 / 292–112 / 341–108 | **DML 1 / 1 / 1 (0 CPU)** | **+213,76 / +299,2** | không |
| M-R (AMD iGPU) | **O1 ORT DirectML** | **fp16** | 1 | **9,03 / 10,09** | 1,56 / 7,45 | **40,25 / 41,65** | 809–66 / 344–104 / 313–100 | **DML 1 / 1 / 1 (0 CPU)** | **+123,42 / +327,8** | không |
| WIN-RTX5070TI | **O2 WinML inbox (`DirectXHighPerformance`)** | **fp32** | auto | **2,78 / 2,97** | 1,57 / 1,21 | **2,47 / 2,57** | 633–338 / 371–199 / 205–181 | DML inbox (WinRT, không lộ profiling) | **+301,03 / +395,5** | không |
| WIN-RTX5070TI | **O2 WinML inbox (`DirectXHighPerformance`)** | **fp16** | auto | **2,91 / 3,20** | 1,60 / 1,30 | **1,85 / 2,04** | 638–336 / 464–265 / 547–205 | DML inbox (WinRT) | **+206,15 / +398,0** | không |
| WIN-RTX5070TI | **O2 Path B (`WindowsAppRuntime 2.7.2` ORT 1.28.3 DML)** | **fp32** | 1 | **2,83 / 3,12** | 1,65 / 1,17 | **2,10 / 2,25** | 415–333 / 209–195 / 191–154 | **DML 1 / 1 / 1 (0 CPU)** | **+301,03 / +365,7** | không |
| M-R (AMD iGPU) | **O2 WinML inbox (`DirectXMinPower`)** | **fp32** | auto | **10,03 / 11,47** | 1,64 / 8,36 | **45,78 / 47,22** | 125–87 / 171–146 / 156–138 | DML inbox (WinRT) | **+213,76 / +143,6** | không |
| WIN-RTX5070TI | **O2 WinML inbox (`Cpu`)** (selfie probe) | **fp32** | auto | — | — | **20,83 / 23,49** | — / — / 104–80 | CPU inbox (ORT 1.17.1, không nạp DML) | — / +165,1 | không |
| WIN-RTX5070TI | O2 WinML → CPU (`SPIKE_FORCE_GPU_FAIL=1`, n=10) | fp32 | auto | 12,13 / 24,92 | 2,64 / 9,56 | 20,14 / 21,06 | 46–27 / 61–59 / 75–75 | CPU inbox | 0,0 / +167,5 | **true** |
| WIN-RTX5070TI | O3 ORT CPU | fp32 | 1 | 8,43 / 9,02 | 1,74 / 6,65 | 37,30 / 39,75 | 12,5–7,9 / 22,5–20,4 / 32,1–36,9 | CPU 119 / 367 / 238 | — / +148,3 | không |
| WIN-RTX5070TI | O3 ORT CPU | fp32 | 4 | 9,75 / 10,19 | 2,44 / 7,33 | 22,03 / 23,49 | 12,7–7,0 / 23,2–20,8 / 32,0–38,2 | CPU 119 / 367 / 238 | — / +150,7 | không |
| WIN-RTX5070TI | O1 → CPU (`SPIKE_FORCE_GPU_FAIL=1`) | fp32 | 1 | 8,57 / 8,88 | — | 36,77 / 38,48 | — | CPU 119 / 367 / 238 | 0,0 / +148 | **true** |
| WIN-RTX5070TI | O1 WARP → CPU (`SPIKE_DML_WARP=1`) | fp32 | 1 | 8,37 / 9,30 | — | 36,90 / 37,99 | — | CPU 119 / 367 / 238 | 0,0 / +148 | **true** (`C0262002`) |
| WSL | O3 ORT CPU | fp32 | 1 | 14,2 / 18,8 | 3,3 / 10,8 | 78,4 / 108,2 | 10–15 / 36–48 / 32–64 | CPU 119 / 367 / 238 | — / +156 | không |
| WSL | O3 ORT CPU | fp32 | 4 | 28,4 / 41,2 | 4,8 / 22,2 | 43,3 / 52,7 | 8–12 / 28–38 / 34–58 | CPU 119 / 367 / 238 | — / +157 | không |
| WSL | O3 ORT CPU | fp16 | 1 | 24,5 / 29,7 | 3,9 / 20,6 | 95,8 / 130,3 | 16–21 / 97–112 / 92–95 | — | — | không |
| WSL | O4 tract | fp32 | 1 (mặc định) | 29,7 / 32,9 | 3,8 / 25,6 | 218,5 / 249,5 | 34–36 / 166–179 / 158–181 | — | — / +91 | không |
| WSL | O1 → CPU (giả lập lỗi GPU) | fp32 | 1 | 16,5 / 17,9 | 3,7 / 12,8 | 88,9 / 109,7 | 5–8 / 20–26 / 26–34 | — | — | **true** |
| M-I, M-B, M-10 | O1 DML / O2 WinML | fp32/fp16 | | **CHƯA KIỂM** | | | | | | |
Chi tiết `first_run` trên Windows (đo ngay lần suy luận đầu sau tạo session, trước parity/warmup): RTX 5070 Ti fp32 det 2,38 / lm 2,66 / selfie 4,99 ms (fp16: 2,30 / 2,54 / 3,80 ms); AMD iGPU fp32 det 2,88 / lm 9,00 / selfie 53,01 ms (fp16: 2,73 / 8,32 / 44,72 ms); Windows CPU 1t det 1,46 / lm 7,18 / selfie 46,65 ms (4t: 1,42 / 7,11 / 29,77 ms).
Chi tiết parity Windows O1 DirectML (so với tensor TFLite tham chiếu):
- **fp32** (RTX 5070 Ti / AMD iGPU): `face_detector` max-abs `0,0061` / `0,0051`; `face_landmarks` NME **`7,44e-7`** / **`6,57e-7`** IOD (p95 `7,92e-7` / `7,05e-7`); `selfie_multiclass_256` IoU min **`0,99994`** mọi lớp (`max-abs ≤ 7,14e-5`); `nonfinite = 0`.
- **fp16** (RTX 5070 Ti / AMD iGPU): `face_detector` max-abs **`14,80`** / **`64,80`** (logit thô); `face_landmarks` NME `0,123%` / `0,096%` IOD (✔ ≤ 1,0%); `selfie_multiclass_256` IoU lớp lớn ≥ `0,9867` / `0,9853`, nhưng lớp `others` xuống **`0,9465`** / **`0,9396`** (**< 0,97**); `nonfinite = 0`.
Các lượt lặp khác trên Linux (ORT 1.24.4 vs 1.31.0 cùng cấu hình 1 luồng): pipeline p50 13,9 vs 18,8; selfie 88 vs 82 → khác biệt nằm trong nhiễu. Không có phiên bản ORT nào hỏng với `ort` + `api-24`.

### 2.4 Ngân sách (Windows thật RTX 5070 Ti + AMD iGPU + Ryzen 9950X3D; M-B GTX 1650 vẫn CHƯA KIỂM)
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Face pipeline p95 GPU (Tier B) | ≤ 30 ms | **3,08 ms** (RTX 5070 Ti fp32) · **10,57 ms** (AMD iGPU fp32) · M-B GTX 1650: — | WIN-RTX5070TI, M-R | ✔ trên dGPU/iGPU đo · M-B **CHƯA KIỂM** |
| Face pipeline p95 CPU | ≤ 120 ms | **9,02 ms** (Win 1t) / **10,19 ms** (Win 4t) · 17,9–24,7 ms (WSL Xeon 1t) | WIN-CPU, WSL | ✔ |
| Selfie p95 GPU (Tier B) | ≤ 25 ms | **2,30 ms** (RTX 5070 Ti fp32) · **45,72 ms** (AMD 2-CU iGPU fp32) · M-B GTX 1650: — | WIN-RTX5070TI, M-R | ✔ RTX · ⚠ AMD 2-CU iGPU vượt 25 ms (vẫn < 100 ms CPU) · M-B **CHƯA KIỂM** |
| Selfie p95 CPU | ≤ 100 ms | **39,75 ms** (Win 1t) / **23,49 ms** (Win 4t) · 89,7–133 ms (WSL Xeon 1t) | WIN-CPU, WSL | ✔ trên Ryzen Win · cần xác nhận trên CPU Tier B |
| Session cold (mỗi model) | ≤ 1,5 s | **0,45–1,37 s** lần đầu (0,16–0,33 s lần 2–3, RTX fp32); **0,29–0,90 s** (AMD iGPU); ≤ 0,04 s (Win CPU) | WIN-RTX5070TI, M-R | ✔ |
| VRAM tăng (3 model) | ≤ 300 MB | **+301,03 MB** (RTX fp32, sát biên) · **+206,15 MB** (RTX fp16) · **+213,76 MB** (AMD iGPU fp32) · **+123,42 MB** (AMD fp16) | WIN-RTX5070TI, M-R | ⚠ RTX fp32 sát biên +1 MB; AMD & fp16 ✔ |
| RAM tăng (3 model, CPU EP) | ≤ 250 MB | **+148,3–150,7 MB** (Win CPU); +155–167 MB (WSL ORT); +91 MB (WSL tract) | WIN-CPU, WSL | ✔ |
| Parity fp32 | NME ≤ 0,5% IOD; IoU ≥ 0,98 | **7,44e-7 IOD** (RTX) / **6,57e-7 IOD** (AMD); IoU ≥ **0,99994** | WIN-RTX5070TI, M-R | ✔ (1 ảnh × 8 biến thể) |
| Parity fp16 | NME ≤ 1,0% IOD; IoU ≥ 0,97 | NME 0,096–0,123% IOD; selfie IoU `others` **0,9396–0,9465 < 0,97** trên DML | WIN-RTX5070TI, M-R | ✘ lớp `others` trên DML ⇒ mặc định fp32 |
| Crash | 0 | 0 trong mọi lượt (RTX DML, AMD DML, Win CPU, `SPIKE_FORCE_GPU_FAIL=1`, WARP `C0262002`, `verify-lock` sai sha256) | WIN + WSL | ✔ |

### 2.5 Kích thước phân phối
| Thành phần | Byte | Ghi chú |
|---|---|---|
| `onnxruntime.dll` (DML build, NuGet `Microsoft.ML.OnnxRuntime.DirectML` 1.24.4) | 17 328 152 | nupkg 12 458 649, sha256 57e9f11b…8681 |
| `onnxruntime_providers_shared.dll` | 22 040 | |
| `DirectML.dll` (x64-win, NuGet `Microsoft.AI.DirectML` 1.15.4) | 18 527 776 | nupkg 202 292 617 (chứa cả bản Xbox), sha256 4e7cb7dd…09b5 |
| WinML phụ thuộc | **0 B (Path A inbox)** · **43 259 952 B (Path B self-contained)** | Path A dùng `Windows.AI.MachineLearning.dll` + `onnxruntime.dll` (1.17.1) + `DirectML.dll` (1.15.6) sẵn trong Win11; Path B (`WindowsAppRuntime 2.7.2`) gồm `Microsoft.Windows.AI.MachineLearning.dll` 979 792 B + `onnxruntime.dll` (1.28.3) 23 579 512 B + `DirectML.dll` (1.15.4) 18 700 648 B |
| `libonnxruntime.so` 1.24.4 / 1.31.0 (Linux CPU) | 22 159 232 / 29 345 384 | chỉ tham khảo WSL; build CPU Windows **chưa đo** |
| `spike-ai-bench` release (tract tĩnh, ORT nạp động) | 24 806 536 | gồm tract-onnx |
| face_detector fp32 / fp16 | 418 485 / 220 803 | |
| face_landmarks fp32 / fp16 | 4 920 990 / 2 559 703 | |
| selfie_multiclass fp32 / fp16 | 16 454 527 / 8 366 814 | |
| **Tổng runtime Windows (không model)** | **35 877 968 (≈ 34,2 MiB)** | ≈ 24% của 150 MB (NFR-021) |
| Model 3 file fp16 / fp32 | 11 147 320 / 21 794 002 | tải lazy, không nằm trong installer |

## 3. Ma trận quyết định (từ plan §2.6) — **điểm theo số đo, 0–5 mỗi tiêu chí, tổng tối đa 500** (T-F03-08)
Chi tiết từng ô (số đo + Gate ✔/✘/KKL + lý do): `report.md` §2. Bảng điểm ước lượng (dấu *) trước đây đã thay bằng điểm theo số đo Windows thật.
| Tiêu chí | Trọng số | O1 ORT+DML | O2 WinML | O3 ORT CPU | O4 tract |
|---|---|---|---|---|---|
| Parity mọi máy (Gate) | 25 | 4 (KKL) | 4 (KKL) | 5 (✔) | 5 (✔) |
| Win10 22H2 (Gate mặc định) | 15 | 4 (KKL) | 2 (KKL) | 4 (KKL) | 4 (KKL) |
| Latency Tier B (Gate mặc định) | 20 | 4 (KKL) | 4 (KKL) | 3 (KKL) | 2 (✘) |
| VRAM/RAM | 10 | 3 | 3 | 4 | 5 |
| Kích thước | 10 | 3 | 3 | 4 | 5 |
| Rủi ro dài hạn | 10 | 2 | 3 | 5 | 3 |
| Độ phức tạp tích hợp Rust | 10 | 4 | 2 | 5 | 4 |
| **Tổng (tối đa 500)** | 100 | **360** | **320** | **425** | **395** |
Gate: không backend GPU nào qua đủ Gate (KKL do BLK-007) → O1 là ứng viên mặc định, chưa chốt; mặc định sản phẩm O3 CPU fp32 (DEC-052). Nếu M-B đo ra O1 đạt Gate → O1 mặc định (luật 1); nếu O1 trượt → luật 3 (CPU-only cho Track A; selfie CPU chạy nền).

## 4. i18n / Tooltip / Guide / A11y
- n/a. Khuyến nghị UX: thông báo "Đang dùng CPU (chậm hơn)" khi `fallback` (dev://degraded {reason:'cpu_fallback'}); selfie CPU ~80–130 ms/ảnh nên chạy nền, không chặn UI.

## 5. Hiến chương
- [x] 1 offline: chạy được trong namespace không mạng (`unshare -rn`)  - [x] 1.3/1.4 không ảnh/đường dẫn rời máy (JSON chỉ chứa số liệu; overlay ra `/tmp`)  - [ ] 7.4 bộ parity đa tông da **KHÔNG đạt** (1 tông da)  - [x] 8.3 lock gate, `dev_only`, `ship:false`  - [x] 12.1 lỗi EP giả lập không crash (NaN thật chưa gặp)  - [x] 13.1 spike trên `main` trong `spikes/` (CHG-014) (không push)

## 6. Vấn đề tồn đọng & ngoại lệ
- **Q1** ADR: bản nháp là `ADR-013-ai-inference-backend.md` (README + DEC-003 gán số ADR cho F01, F02, F03 theo thứ tự 011, 012, 013; yêu cầu giao việc ghi số của F02 cho F03 nên đã theo repo — PM xác nhận đánh số).
- **Q3 (DEC-008)** Cặp phiên bản: `ort =2.0.0-rc.15` + feature `api-24` + ORT **1.24.4** (CPU và DML dùng chung một bản vì NuGet ORT-DML không có > 1.24.4). `api-31` (mặc định của rc.15, nhắm ORT 1.31) cũng chạy với ORT 1.31.0 nhưng sẽ không khớp bản DML. **Đã kiểm trên cả Linux CPU và Windows (CPU + DirectML trên RTX 5070 Ti và AMD Radeon iGPU)**. `01_CI_CD.md` (ORT 1.20.1) và `04_AI_SUBSYSTEM` ("1.20+") lỗi thời.
- **Q4 Legal**: EULA `Microsoft.AI.DirectML` §1a cho phép phân phối "in applications and services you develop" chạy trên Windows/Xbox; §3e cấm phát hành độc lập. Cần Legal xác nhận. EULA gói WinML (`requireLicenseAcceptance=true`) chưa đọc.
- **Q5** Ngưỡng §5: đề xuất giữ; selfie CPU ≤ 100 ms sát biên trên Xeon 2,1 GHz → cần số Tier B thật trước khi khóa.
- **Q6** Selfie Multiclass: model card Google ghi "Licensed under Apache License 2.0" (sha256 PDF trong lock) nhưng **xác nhận văn bản vẫn CHƯA có** (issue #6425) → giữ `ship:false`, `dev_only:true`; dataset huấn luyện không công bố (`LicenseRef-Undisclosed`, `commercial_ok: unknown`). Trong schema v1 không có trường `blocked`; trạng thái chặn = `ship:false` + `dev_only:true` + ghi chú.
- **Q7** Công cụ dev-only ghi trong `spikes/ai-bench/requirements.txt` (đều Apache-2.0/MIT/BSD; scikit-image chỉ để lấy ảnh NASA). Crate trong `spikes/ai-bench` (standalone workspace): `ort` (MIT/Apache), `ort-sys`, `tract-*` 0.23.11 (MIT/Apache), `image` 0.25, `sha2` 0.10, `libloading`, `windows` 0.62 (Windows-only, BOM §16 #22); `cargo deny check` sạch, **không sửa `deny.toml`**.
- Blocklist driver/precision đề xuất: **mặc định fp32** trên mọi GPU DirectML (fp16 cho IoU lớp `others` < 0,97 và logit max-abs 14,8–64,8 trên cả NVIDIA RTX 5070 Ti lẫn AMD Radeon iGPU); `blocklist` driver rỗng trên 2 GPU đã đo.
- Việc dở/rủi ro kỹ thuật: (1) ~~VRAM qua DXGI, chọn adapter VRAM lớn nhất, số node theo EP, đo RAM Windows, `first_run` trước parity, `verify-lock`, validator schema Rust~~ → **đã hoàn thiện & kiểm chứng trên Windows (T-F03-03)**; (2) ~~`winml_probe()` vẫn là stub (T-F03-05)~~ → **đã hiện thực `backend/winml.rs` (feature `winml`) & đo thật trên Win11 26H2 (T-F03-05); còn thiếu máy Win10 22H2 (BLK-007)**; (3) ROI sai lệch ở ảnh tối (11,4% IOD) cần xử lý ở M03; (4) detector short-range bỏ sót mặt nhỏ; (5) "cold process" 3 lần vẫn đo 3 lần tạo session trong cùng tiến trình (lần 1 lạnh: 0,45–1,37 s trên RTX; lần 2–3 ấm cache shader: 0,16–0,33 s).
- Doc cần sửa (spec Q2): `04_AI_SUBSYSTEM` §2 (registry mẫu BiSeNet), `02_DEV_ENV_WSL` §10, IMP-AI-006, PROJECT_BRIEF dòng "Models: BiSeNet", `01_CI_CD.md` (ORT_VERSION); cập nhật `contracts/inference-backend.md` §3: input detector `[-1,1]`, landmark/selfie `[0,1]`, landmark ONNX có 3 output (`[1,1,1,1434]`, flag, flag), selfie ra **xác suất đã softmax** (không cần softmax thêm), selfie dùng stretch 256² (không letterbox).
- Chuyển giao: SPEC-M02 (cặp phiên bản, trait `Session`, fallback), M03 (anchor/ROI/NMS đã có test, `mp.rs`), M04 (selfie 6 lớp; fp32 mặc định khi cần IoU≥0,98).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Legal: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [x] V-Q3: Kiểm cặp ort/ORT 1.24.4 trên Windows (CPU và DML trên RTX 5070 Ti + AMD Radeon iGPU — T-F03-03).
- [ ] V-Q4: Legal xác nhận điều khoản tái phân phối `DirectML.dll` (EULA §1a/§3e) trước SPEC-M02 Approved.
- [ ] V-Q5: Đo selfie CPU ≤ 100 ms và các ngưỡng §5 trên Tier B (Windows) rồi khóa ngưỡng (đã đo trên Ryzen 9950X3D + RTX 5070 Ti + AMD iGPU; còn thiếu máy Tier B thật).
- [ ] V-Q6: Legal/PO xác nhận văn bản license weights Selfie Multiclass trước M-Beta (issue #6425); thiếu thì dùng Selfie Segmenter 2 lớp.
- [ ] V-Q8: Đo DirectML trên M-I/M-B/M-A và Windows 10 22H2: latency, parity, VRAM (điều kiện ADR-013; đã có RTX 5070 Ti + AMD iGPU trên Win11 26H2, còn thiếu M-I/M-B/M-10).
