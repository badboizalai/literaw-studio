# O2 WinML probe — kết quả đo thực tế & ghi chú (SPEC-F03 T-F03-05)

- **Trạng thái:** Đã chạy thật trên **Windows 11 `26300.10251 (26H2)`** (RTX 5070 Ti dGPU + AMD Radeon iGPU + Ryzen 9 9950X3D) ngày 2026-12-19; **Windows 10 22H2 (build 19045) CHƯA KIỂM** (không có máy Win10 22H2 — BLK-007).
- **Code probe:** `spikes/ai-bench/src/backend/winml.rs` (feature `winml`), lệnh `spike-ai-bench winml-probe` và `spike-ai-bench --backend winml`; test `TC-INT-SPKAI-005` xanh trên cả Linux và Windows (`20/20 passed`).

## 1. Trả lời 3 câu hỏi DoD (AC-F03-07 / SQ3)

| Câu hỏi | Kết luận | Bằng chứng thực đo |
|---|---|---|
| **1. Gọi được từ Rust?** | **CÓ — 2 đường:** **(A)** WinRT inbox `Windows.AI.MachineLearning` trực tiếp qua crate `windows = "0.62"` (feature `AI_MachineLearning`, 0 DLL ngoài, chỉ 1 khối `unsafe` cho `RoInitialize`); **(B)** Nạp `onnxruntime.dll` (`1.28.3`) của Windows App SDK 2.x (`Microsoft.WindowsAppRuntime.2` 2.7.2) qua `ort =2.0.0-rc.15` (`load-dynamic`, `api-24`). Riêng WinRT của `Microsoft.Windows.AI.MachineLearning.winmd` (Windows App SDK) chưa có crate Rust chính thức (cần `windows-bindgen` + bootstrap `MddBootstrapInitialize2` cho app Win32 unpackaged). | `winml.rs`, `cargo test --features "directml winml"` (20/20 xanh trên Win11), chạy thật cả 3 model opset 17 trên Path A và Path B (§3). |
| **2. Chạy trên Windows 10 22H2 (NFR-022)?** | **CHƯA KIỂM (không có máy Win10 22H2 / BLK-007).** Phân tích kỹ thuật: **(A) Inbox WinML** gắn chặt bản ORT trong OS — Win11 26H2 cài `onnxruntime.dll` **1.17.1** (hỗ trợ opset 17), nhưng Win10 22H2 (19045) đóng băng inbox WinML thế hệ cũ (~opset 12) nên rủi ro rất cao từ chối model opset 17; **(B) Windows App SDK `Microsoft.Windows.AI.MachineLearning`** ghi trong `.nuspec` `"Minimum OS: Windows 10 19H1 (Build 18362)"`, có khả năng chạy Win10 22H2 nhưng cần máy thật xác nhận + Legal duyệt EULA. | `GetVersionInfo` DLL OS (§2), `.nuspec` NuGet (§4). |
| **3. EP thực tế được chọn là gì?** | **DirectML EP** cho mọi chế độ GPU (`DirectXHighPerformance`, `DirectXMinPower`, `DirectX`) và **ORT CPU EP** cho `Default`/`Cpu`. Không có vendor EP nào (TensorRT/OpenVINO/QNN) được cài sẵn trên máy (`Get-AppxPackage "*ExecutionProvider*"` rỗng). | `GetModuleHandleW` + `GetModuleFileNameW` + khớp LUID `DisplayAdapterId` với DXGI (§2–§3). |

## 2. Thành phần OS & Windows App SDK đo được trên máy Windows 11 (`26300.10251 / 26H2`)

### Path A — Inbox WinML (`C:\Windows\System32\`)
| File | Kích thước (B) | FileVersion / ProductVersion | Ghi chú |
|---|---:|---|---|
| `Windows.AI.MachineLearning.dll` | 1 196 848 | `1.17.260914-0959.1.os-germanium.2f9444f` | Nạp ngay khi kích hoạt WinRT `LearningModelDevice` |
| `onnxruntime.dll` | 10 675 544 | `1.17.260914-0959.1.os-germanium.2f9444f` (ORT **1.17.1**) | Nạp khi tạo `LearningModelSession`. Thử nạp thẳng bằng `ort =2.0.0-rc.15` (`api-24`) → lỗi: `expected version >= '1.24.x', but got '1.17.1'` |
| `DirectML.dll` | 10 239 288 | `1.15.6+260914-0959.1.os-germanium.2f9444f` | Chỉ nạp khi chọn `DirectX*`; **không nạp** khi chọn `Cpu` (`loaded=false`) |
| `winml.dll` | 65 536 | `10.0.26100.9711` | Không được nạp trong tiến trình WinRT |

Khớp `LearningModelDeviceKind` → LUID → DXGI adapter (chạy bằng `spike-ai-bench winml-probe`):
- `DirectXHighPerformance` → LUID `0x0000000000013d7f` → **NVIDIA GeForce RTX 5070 Ti** (15 995 MB VRAM, driver `32.0.16.2124`) → DirectML
- `DirectXMinPower` → LUID `0x0000000000017171` → **AMD Radeon(TM) Graphics** (485,8 MB VRAM, driver `32.0.21045.35002`) → DirectML
- `DirectX` → LUID `0x0000000000013d7f` → **NVIDIA GeForce RTX 5070 Ti** → DirectML
- `Default` → LUID `null` → **CPU**
- `Cpu` → LUID `null` → **CPU**

### Path B — Windows App SDK 2.x (`Microsoft.WindowsAppRuntime.2_2.7.2.0_x64__8wekyb3d8bbwe`)
| File | Kích thước (B) | FileVersion / ProductVersion | Ghi chú |
|---|---:|---|---|
| `Microsoft.Windows.AI.MachineLearning.dll` | 979 792 | `2.5.103.17196` (`2.5.103+432c15b8f2`) | Kèm `.winmd` 19 992 B; không có crate Rust chính thức |
| `onnxruntime.dll` | 23 579 512 | `1.28.3.20261013.1.1b92d6e` | `ort::info()` báo `git-commit-id=0d68ff6b3b, fp8-kv-cache=1, Release`; tương thích `ort` `api-24` + DirectML |
| `DirectML.dll` | 18 700 648 | `1.15.4+241025-1615.1.dml-1.15.fac7597` | Tổng 3 DLL nếu self-contained ≈ **43,3 MB** (lớn hơn O1 ORT-DML 35,9 MB) |

## 3. Số đo thật trên Windows 11 (`26300.10251 / 26H2`)

Cấu hình đo: 10 lần warm-up + **100 lần ấm**, 3 lần tạo session trong cùng tiến trình, đối chiếu tensor tham chiếu TFLite (8 biến thể ảnh NASA public-domain).

### 3.1 Probe 1 model (`selfie_multiclass_256x256.fp32.onnx`) — `spike-ai-bench winml-probe`
| Chế độ WinML (Path A inbox) | Adapter / EP | Session tạo 3× (ms) | `first_run` (ms) | Warm p50 / p95 (ms) | VRAM Δ / RAM Δ (MB) | Parity IoU min / max-abs |
|---|---|---:|---:|---:|---:|---|
| `DirectXHighPerformance` | RTX 5070 Ti (DirectML) | 1624,9 / 399,1 / 388,3 | 8,69 | **2,45 / 2,54** | +264,47 / +345,5 | 0,999942 / 7,14e-5 (0 NaN) |
| `DirectXMinPower` | AMD Radeon iGPU (DirectML) | 215,8 / 174,6 / 171,8 | 55,74 | **44,53 / 45,68** | +172,27 / +131,6 | 0,999942 / 6,85e-5 (0 NaN) |
| `Cpu` | Ryzen 9950X3D (ORT CPU) | 103,9 / 81,5 / 79,8 | 36,66 | **20,83 / 23,49** | — / +165,1 | 0,999942 / 5,63e-5 (0 NaN) |

### 3.2 Benchmark đủ 3 model + `face_pipeline` so sánh O2 WinML vs O1 ORT+DirectML
| Backend / Đường gọi | Máy / GPU | Prec | Face pipeline p50/p95 (ms) | Selfie 256² p50/p95 (ms) | VRAM Δ (3 model, MB) | RAM Δ (MB) | Parity chính (NME / Selfie IoU min) | DLL kèm installer |
|---|---|---|---:|---:|---:|---:|---|---:|
| **O1** ORT-DML 1.24.4 + DML 1.15.4 (T-F03-03) | RTX 5070 Ti | fp32 | 2,84 / 3,08 | 2,11 / 2,30 | +301,03 | +423,1 | 7,44e-7 / 0,999942 | 35,9 MB |
| **O2 Path A** Inbox WinML (`DirectXHighPerformance`) | RTX 5070 Ti | fp32 | **2,78 / 2,97** | **2,47 / 2,57** | **+301,03** | +395,5 | 7,44e-7 / 0,999942 | **0 B** (inbox OS) |
| **O2 Path A** Inbox WinML (`DirectXHighPerformance`) | RTX 5070 Ti | fp16 | 2,91 / 3,20 | 1,85 / 2,04 | +206,15 | +398,0 | 0,123% / `others` **0,9465 < 0,97** (det max-abs 14,80) | **0 B** |
| **O2 Path B** WindowsAppRuntime 2.7.2 ORT 1.28.3 (`ort` DML) | RTX 5070 Ti | fp32 | **2,83 / 3,12** | **2,10 / 2,25** | **+301,03** | +365,7 | 7,44e-7 / 0,999942 (DML 1/1/1 node) | ~43,3 MB (hoặc framework-dep) |
| **O1** ORT-DML 1.24.4 (T-F03-03) | AMD Radeon iGPU | fp32 | 9,75 / 10,57 | 44,27 / 45,72 | +213,76 | +299,2 | 6,57e-7 / 0,999942 | 35,9 MB |
| **O2 Path A** Inbox WinML (`DirectXMinPower`) | AMD Radeon iGPU | fp32 | **10,03 / 11,47** | **45,78 / 47,22** | **+213,76** | +143,6 | 6,57e-7 / 0,999942 | **0 B** |
| **O2 Path A** Fallback (`SPIKE_FORCE_GPU_FAIL=1`, n=10) | WinML-Cpu | fp32 | 12,13 / 24,92 | 20,14 / 21,06 | 0,0 | +167,5 | 6,71e-7 / 0,999942 (`fallback=true`, 0 crash) | **0 B** |

Nhận xét từ số đo:
- VRAM Δ (+301,03 MB RTX fp32, +206,15 MB RTX fp16, +213,76 MB AMD iGPU fp32) và sai số parity (kể cả lỗi fp16 `others` IoU `0,9465` và `face_detector` max-abs `14,804`) **trùng khít đến chữ số thứ 6** giữa O1 ORT-DML và O2 Inbox WinML ⇒ khẳng định O2 WinML GPU chỉ là lớp bọc WinRT lên DirectML.
- Độ trễ selfie của O2 Path A cao hơn O1 ~0,25–0,35 ms trên RTX (2,47 vs 2,11 ms) do copy `TensorFloat` qua WinRT (`CreateFromShapeArrayAndDataArray` / `GetAsVectorView::GetMany`).
- O2 Path A không lộ ORT profiling (`nodes_per_provider` rỗng), không chỉnh được số luồng CPU, và phụ thuộc hoàn toàn phiên bản ORT của hệ điều hành.

## 4. Bằng chứng gói NuGet (ghi nhận từ 2026-12-16)
| Gói NuGet | Phiên bản mới nhất | Thông tin từ `.nuspec` |
|---|---|---|
| `Microsoft.Windows.AI.MachineLearning` | 2.6.93 stable | Cung cấp Windows ML runtime + ORT 1.30.1 + DirectML; `"Minimum OS: Windows 10 19H1 (Build 18362) or later. For support down to 17763 install Microsoft.WindowsAppSDK.ML"`; `requireLicenseAcceptance=true` (EULA chưa qua Legal). |
| `Microsoft.WindowsAppSDK.ML` | 2.7.2 | Phụ thuộc `Microsoft.WindowsAppSDK.Base/Foundation` 2.7.2 + `Microsoft.Windows.AI.MachineLearning`; chỉ có nhóm `native` + `.NET`, không có binding Rust. |
| `Microsoft.ML.OnnxRuntime.DirectML` | 1.24.4 (cuối cùng) | Không có bản DML ≥ 1.25 trên NuGet → xác nhận DirectML ở chế độ bảo trì (RISK-005). |

## 5. Khuyến nghị & bước tiếp theo
1. **Cho LiteRAW 1.0 (NFR-022 bắt buộc Windows 10 22H2):** **KHÔNG chọn O2 WinML làm mặc định 1.0.** Giữ **O1 ORT 1.24.4 + DirectML 1.15.4** làm mặc định và **O3 ORT CPU** làm fallback 1 (đồng nhất phiên bản ORT/opset giữa Win10 và Win11, kiểm soát chọn adapter VRAM lớn nhất, profiling node EP, cùng API `ort`).
2. **Bước tiếp theo cho Win10 22H2 (BLK-007):** Khi có máy Windows 10 22H2 (build 19045), chạy đúng lệnh `spike-ai-bench.exe winml-probe --model selfie_multiclass_256x256.fp32.onnx --ref-dir <ref> --winml-device high-perf` để chốt thực nghiệm xem inbox WinML trên Win10 22H2 có từ chối opset 17 hay không.
3. **Hướng dự phòng dài hạn (RISK-005 khi bỏ hỗ trợ Win10 hoặc cần ORT > 1.24):**
   - Nếu cần loại 35,9 MB DLL trên Windows 11+: có thể bật **O2 Path A (Inbox WinML)** sau feature flag.
   - Nếu cần ORT mới (1.28+/1.30+) hoặc vendor EP trong tương lai: đánh giá **O2 Path B** (`Microsoft.Windows.AI.MachineLearning` + `ort` `load-dynamic`) sau khi Legal duyệt EULA `requireLicenseAcceptance=true`.
