---
id: VER-F03
spec: SPEC-F03
status: Draft            # phần Linux/CPU đã đo; phần Windows/GPU CHƯA CHẠY (xem "Chưa kiểm")
date: 2026-12-16
---
# Báo cáo kiểm chứng — SPEC-F03 (Spike AI runtime)

> **Phạm vi đã chạy:** Linux sandbox (Intel Xeon 2,1 GHz, 4 vCPU ảo, 15,7 GB, **không GPU**, mạng host bị lọc, không Windows). Chỉ O3 (ORT CPU) và O4 (tract) có số đo thật.
> **CHƯA CHẠY / CHƯA KIỂM:** O1 (ORT+DirectML), O2 (WinML), mọi thứ trên Windows 10/11, VRAM, driver iGPU, fp16 trên GPU, CI GitHub. Ô tương ứng ghi **CHƯA KIỂM**, không có số ước lượng.
> **Độ nhiễu:** VM dùng chung — cùng cấu hình lặp lại cho p50 lệch tới ±30–50% (ví dụ selfie 4 luồng: 43 ms ở lượt cuối, 105–160 ms ở lượt trước). Mọi số latency là **tham khảo**, không dùng làm gate cho Tier B.
> Số liệu thô: `spikes/ai-bench/results/wsl-cpu/*.json` (24 bản ghi, hợp lệ `contracts/ai-bench-result.schema.json`).

## 0. Câu trả lời spike & quyết định
| Câu hỏi | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 Chuyển đổi + parity (fp32/fp16), op tùy biến | **Có.** tf2onnx 1.17.0 chuyển cả 3 model sang ONNX opset 17 ngay lần đầu (~5 s/model), **không có op tùy biến**, `onnx.checker` OK cho 6 file. Parity fp32 vs TFLite: NME ≤ 7,2e-7 IOD, IoU ≥ 0,99994; fp16: NME 0,044–0,051% IOD, IoU lớp ≥1% diện tích ≥ 0,978 — đạt ngưỡng AC-F03-04 trên **bộ nhỏ (1 ảnh × 8 biến thể)**; 60 ảnh đa tông da **chưa có** | §2.1, `parity_report.json` |
| SQ2 ORT+DML trên ma trận GPU | **CHƯA KIỂM** (không GPU/Windows). Mã đường DML nằm sau feature `directml` (biên dịch + clippy sạch trên Linux, chạy chưa). Phát hiện liên quan: NuGet ORT-DirectML **dừng ở 1.24.4** | §2.5, `WINML_NOTES.md` |
| SQ3 WinML từ Rust; Win10 22H2 | **Không kết luận.** Chỉ có bằng chứng nuspec: gói `Microsoft.Windows.AI.MachineLearning` ghi "Minimum OS Windows 10 19H1 (18362)"; không có phép chiếu Rust chính thức; EULA cần Legal đọc | `spikes/ai-bench/WINML_NOTES.md` |
| SQ4 ORT CPU vs tract | tract **chạy đủ 3 model fp32, parity y hệt ORT** (không op thiếu) nhưng **chậm hơn 1,8–2,8×** (pipeline p50 29,7 vs 14,2–17,1 ms; selfie 218 vs 78–89 ms), ít RAM hơn (+91 vs +156 MB), không DLL ngoài; fp16 trên tract không dùng được (không xong sau >8 phút, ORT fp32 xong cả bộ trong ~40 s → đã kill) | §2.3, §2.4 |
| SQ5 Kích thước gói vs NFR-021 | Runtime Windows ORT-DML 1.24.4 + DirectML 1.15.4 = **35,9 MB** (24% của 150 MB); model fp16 10,6 MiB / fp32 20,8 MiB (không tính vào installer, tải lazy) | §2.5 |
| SQ6 Crash / fp16 sai / blocklist | GPU **CHƯA KIỂM**. CPU: fp16 chạy đúng nhưng **chậm hơn fp32** (cast) → fp16 chỉ dành GPU. Giả lập lỗi GPU (`SPIKE_FORCE_GPU_FAIL=1`) → tự rơi CPU, `fallback:true`, parity y hệt, không crash. Cảnh báo DEC-033: IoU fp16↔fp32 lớp nhỏ (`others` 2,2%) = 0,9785 < 0,98 | §2.1, §6 |
| **Quyết định (ĐỀ XUẤT, chưa chốt)** | mặc định **O1 ORT+DML (tạm, chưa qua Gate)** · fallback 1 **O3 ORT CPU fp32** · fallback 2 (tùy chọn) O4 tract · precision: GPU fp16 chỉ sau khi parity DML đạt, CPU luôn fp32 · luật §2.6 áp dụng: 1 (mặc định = GPU điểm cao nhất qua Gate — Gate chưa đo được), O4 không nhanh hơn O3 ≥20% nên không thay O3; luật 3 chưa kích hoạt | ADR-013 (đề xuất) |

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
| AC-F03-01 | REQ-F03-01, 11 | TC-INT-SPKAI-001 | **Một phần**: ADR-013 (đề xuất) + ma trận có điểm, nhưng Gate Windows/GPU chưa đo; không có commit nào vào `main` | file này, `docs/04-architecture/adr/ADR-013-ai-inference-backend.md` |
| AC-F03-02 | REQ-F03-02 | TC-INT-SPKAI-002 | **Đạt** (2 entry hợp lệ, `dev_only`, `ship:false`, sha256 khớp file thật; harness tự kiểm sha256 ONNX với lock) | `cargo run -p speclint -- models --profile dev` → 0 lỗi, 2 cảnh báo `MODEL_UNAPPROVED` (đúng dự kiến) |
| AC-F03-03 | REQ-F03-03 | TC-INT-SPKAI-003 | **Đạt** (6/6 ONNX, checker OK, không op tùy biến). Lệnh dùng `export_onnx.py --models-dir … --out … --all --fp16` (không có cờ `-I` trong script, chạy `python -I script`) | `models.lock.json` `files[].conversion` |
| AC-F03-04 | REQ-F03-04 | TC-GOLD-SPKAI-001/002 | **Một phần**: đạt trên 8 biến thể của 1 ảnh; thiếu 60 ảnh & nhóm tông da | §2.1 |
| AC-F03-05 | REQ-F03-05 | TC-PERF-SPKAI-001, TC-UNIT-SPKAI-001 | **Một phần**: O3 đủ cold/first/p50/p95/RAM/parity (JSON hợp lệ schema); O1 và VRAM **CHƯA KIỂM**; số node theo EP chưa lấy (ORT API không phơi trực tiếp — cần log verbose trên Windows) | `results/wsl-cpu/` |
| AC-F03-06 | REQ-F03-06 | TC-INT-SPKAI-004 | **Đạt cho giả lập**: `SPIKE_FORCE_GPU_FAIL=1` và "build không có feature directml" → `fallback:true`, đầu ra CPU parity y hệt; tiến trình không crash. NaN thật từ GPU **CHƯA KIỂM** (có `AiError::NonFinite` → đường fallback ở mức session, chưa kích hoạt) | `O1-forcefail-fallback-fp32-t1.json` |
| AC-F03-07 | REQ-F03-07 | TC-INT-SPKAI-005 | **Không kết luận** (không Windows) | `WINML_NOTES.md` |
| AC-F03-08 | REQ-F03-08 | TC-PERF-SPKAI-002 | **Đạt** (trên Linux CPU, không phải M-B) | §2.3 |
| AC-F03-09 | REQ-F03-09 | TC-INT-SPKAI-006 | **Đạt trên Linux**: chạy trong `unshare -rn` (không mạng) cho kết quả y hệt; kết quả JSON chỉ có số liệu và tên biến thể; overlay ghi ra `/tmp` (`--overlay-dir`), không vào repo | `unshare -rn target/release/spike-ai-bench …` |
| AC-F03-10 | REQ-F03-10 | TC-PERF-SPKAI-003 | **Đạt (đo từ gói NuGet/tarball chính thức)**, chưa đo installer thật | §2.5 |
| AC-F03-11 | REQ-F03-12 | TC-INT-SPKAI-007 | **CHƯA KIỂM**: `.github/workflows/spike-ai.yml` đã viết, chưa chạy trên GitHub | workflow |
| (unit) | — | TC-UNIT-SPKAI-001/002 | **Đạt** 7 test (anchor 896, NMS, decode, ROI, argmax/IoU, NME, percentile); schema validator: kiểm bằng `jsonschema` (Python) trên 24 bản ghi; test Rust cho validator chưa viết | `cargo nextest run -p spike-ai-bench` |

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
| WSL (sandbox) | Intel Xeon 2,10 GHz (AVX-512, 4 vCPU ảo) | 15,7 GB | không | — | — | Linux 6.18.44 | ORT 1.24.4 (commit 2d924974ef) và 1.31.0 · `ort =2.0.0-rc.15` feature `api-24` · tract 0.23.11 | VM nhiễu |
| M-I, M-B, M-A, M-R, M-10 | **CHƯA KIỂM** | | | | | | | BLK-007 |
| CI | **CHƯA KIỂM** | | WARP | | | | | `spike-ai.yml` chưa chạy |

### 2.3 Latency ấm p50/p95 (ms) — lần chạy cuối, 100 lần sau 10 khởi động, ORT 1.24.4; [session_create 3 lần]
Pipeline = detector + landmark, 1 mặt, gồm pre (letterbox, warp ROI) + infer + post (decode/NMS ≈ 0,01 ms).
| Máy | Backend | Prec | Luồng | Face pipeline | pre / infer | Selfie 256² | Session tạo (ms) det / lm / selfie | Fallback |
|---|---|---|---|---|---|---|---|---|
| WSL | O3 ORT CPU | fp32 | 1 | 14,2 / 18,8 | 3,3 / 10,8 | 78,4 / 108,2 | 10–15 / 36–48 / 32–64 | không |
| WSL | O3 ORT CPU | fp32 | 4 | 28,4 / 41,2 | 4,8 / 22,2 | 43,3 / 52,7 | 8–12 / 28–38 / 34–58 | không |
| WSL | O3 ORT CPU | fp16 | 1 | 24,5 / 29,7 | 3,9 / 20,6 | 95,8 / 130,3 | 16–21 / 97–112 / 92–95 | không |
| WSL | O4 tract | fp32 | 1 (mặc định) | 29,7 / 32,9 | 3,8 / 25,6 | 218,5 / 249,5 | 34–36 / 166–179 / 158–181 | không |
| WSL | O1 → CPU (giả lập lỗi GPU) | fp32 | 1 | 16,5 / 17,9 | 3,7 / 12,8 | 88,9 / 109,7 | 5–8 / 20–26 / 26–34 | **true** |
| M-I, M-B, M-A, M-10 | O1 DML / O2 WinML | fp32/fp16 | | **CHƯA KIỂM** | | | | |
Các lượt lặp khác (ORT 1.24.4 vs 1.31.0 cùng cấu hình 1 luồng): pipeline p50 13,9 vs 18,8; selfie 88 vs 82 → khác biệt nằm trong nhiễu. Không có phiên bản ORT nào hỏng với `ort` + `api-24`.

### 2.4 Ngân sách (đo trên Linux CPU — KHÔNG phải M-B; chỉ tham khảo)
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Face pipeline p95 GPU (Tier B) | ≤ 30 ms | — | M-B | **CHƯA KIỂM** |
| Face pipeline p95 CPU | ≤ 120 ms | 17,9–24,7 (1 luồng, 5 lượt chạy); 41,2 (4 luồng, nhiễu) | WSL Xeon | ✔ (dư ~6×) |
| Selfie p95 GPU (Tier B) | ≤ 25 ms | — | M-B | **CHƯA KIỂM** |
| Selfie p95 CPU | ≤ 100 ms | 89,7–133 (1 luồng, 4 lượt), 52,7 (4 luồng, lượt tốt) | WSL Xeon | ⚠ sát ngưỡng; cần đo i5/Ryzen Tier B thật |
| Session cold (mỗi model) | ≤ 1,5 s | ≤ 0,18 s (CPU; ORT), ≤ 0,18 s (tract) | WSL | ✔ CPU · GPU **CHƯA KIỂM** |
| VRAM tăng (3 model) | ≤ 300 MB | — | | **CHƯA KIỂM** |
| RAM tăng (3 model, CPU EP) | ≤ 250 MB | ORT: +155–167 MB (HWM 197–209 MB tổng); tract: +91 MB | WSL | ✔ |
| Parity fp32 | NME ≤ 0,5% IOD; IoU ≥ 0,98 | 7e-7 IOD; ≥ 0,99994 | — | ✔ (1 ảnh) |
| Parity fp16 | NME ≤ 1,0% IOD; IoU ≥ 0,97 | 0,05% IOD; ≥ 0,978 | — | ✔ (1 ảnh) · ⚠ DEC-033 (0,98) |
| Crash | 0 | 0 trong mọi lượt (kể cả đường fallback giả lập, thử sửa file → `AiError::Integrity`) | WSL | ✔ |

### 2.5 Kích thước phân phối
| Thành phần | Byte | Ghi chú |
|---|---|---|
| `onnxruntime.dll` (DML build, NuGet `Microsoft.ML.OnnxRuntime.DirectML` 1.24.4) | 17 328 152 | nupkg 12 458 649, sha256 57e9f11b…8681 |
| `onnxruntime_providers_shared.dll` | 22 040 | |
| `DirectML.dll` (x64-win, NuGet `Microsoft.AI.DirectML` 1.15.4) | 18 527 776 | nupkg 202 292 617 (chứa cả bản Xbox), sha256 4e7cb7dd…09b5 |
| WinML phụ thuộc | **không đo** | `Microsoft.Windows.AI.MachineLearning` (kèm ORT 1.30.1) — framework-dependent, chưa tải |
| `libonnxruntime.so` 1.24.4 / 1.31.0 (Linux CPU) | 22 159 232 / 29 345 384 | chỉ tham khảo WSL; build CPU Windows **chưa đo** |
| `spike-ai-bench` release (tract tĩnh, ORT nạp động) | 24 806 536 | gồm tract-onnx |
| face_detector fp32 / fp16 | 418 485 / 220 803 | |
| face_landmarks fp32 / fp16 | 4 920 990 / 2 559 703 | |
| selfie_multiclass fp32 / fp16 | 16 454 527 / 8 366 814 | |
| **Tổng runtime Windows (không model)** | **35 877 968 (≈ 34,2 MiB)** | ≈ 24% của 150 MB (NFR-021) |
| Model 3 file fp16 / fp32 | 11 147 320 / 21 794 002 | tải lazy, không nằm trong installer |

## 3. Ma trận quyết định (từ plan §2.6) — **điểm tạm, 0–5 mỗi tiêu chí, tổng tối đa 500**
Điểm O1/O2 là **ước lượng trước khi đo** (đánh dấu *); không dùng để chốt. O3/O4 dựa số đo Linux.
| Tiêu chí | Trọng số | O1 ORT+DML | O2 WinML | O3 ORT CPU | O4 tract |
|---|---|---|---|---|---|
| Parity mọi máy (Gate) | 25 | 3* (CPU parity đã có, GPU chưa) | 2* | 5 | 5 |
| Win10 22H2 (Gate mặc định) | 15 | 4* (DML hỗ trợ Win10; chưa chạy) | 3* (nuspec ≥18362; chưa chạy) | 4 (chưa chạy trên Win) | 4 |
| Latency Tier B (Gate mặc định) | 20 | 3* (chưa đo) | 3* | 3 (pipeline ✔, selfie sát ngưỡng) | 2 (selfie 218 ms ≫ 100) |
| VRAM/RAM | 10 | 3* | 3* | 4 (+156 MB) | 5 (+91 MB) |
| Kích thước | 10 | 3 (36 MB) | 3* | 4 | 5 (không DLL) |
| Rủi ro dài hạn | 10 | 2 (DML bảo trì; NuGet ORT-DML dừng ở 1.24.4) | 4* (hướng của Microsoft) | 5 | 3 (một nhà bảo trì, không fp16, op coverage hẹp) |
| Độ phức tạp tích hợp Rust | 10 | 4 (cùng API `ort`) | 1* (WinRT/App SDK, chưa có đường Rust) | 5 | 4 |
| **Tổng (tối đa 500)** | 100 | **315*** | **265*** | **425** | **395** |
Gate: O1/O2 chưa thể "qua Gate" (không có số đo Windows) → **không đủ cơ sở chốt mặc định**; ADR-013 ở trạng thái `proposed`. Nếu M-B đo ra O1 đạt Gate latency/parity → O1 mặc định (luật 1); nếu O1 trượt → luật 3 (CPU-only cho Track A, face pipeline CPU đã đạt, selfie cần xác nhận trên CPU Tier B).

## 4. i18n / Tooltip / Guide / A11y
- n/a. Khuyến nghị UX: thông báo "Đang dùng CPU (chậm hơn)" khi `fallback` (dev://degraded {reason:'cpu_fallback'}); selfie CPU ~80–130 ms/ảnh nên chạy nền, không chặn UI.

## 5. Hiến chương
- [x] 1 offline: chạy được trong namespace không mạng (`unshare -rn`)  - [x] 1.3/1.4 không ảnh/đường dẫn rời máy (JSON chỉ chứa số liệu; overlay ra `/tmp`)  - [ ] 7.4 bộ parity đa tông da **KHÔNG đạt** (1 tông da)  - [x] 8.3 lock gate, `dev_only`, `ship:false`  - [x] 12.1 lỗi EP giả lập không crash (NaN thật chưa gặp)  - [x] 13.1 spike trên `main` trong `spikes/` (CHG-014) (không push)

## 6. Vấn đề tồn đọng & ngoại lệ
- **Q1** ADR: bản nháp là `ADR-013-ai-inference-backend.md` (README + DEC-003 gán số ADR cho F01, F02, F03 theo thứ tự 011, 012, 013; yêu cầu giao việc ghi số của F02 cho F03 nên đã theo repo — PM xác nhận đánh số).
- **Q3 (DEC-008)** Cặp phiên bản: `ort =2.0.0-rc.15` + feature `api-24` + ORT **1.24.4** (CPU và DML dùng chung một bản vì NuGet ORT-DML không có > 1.24.4). `api-31` (mặc định của rc.15, nhắm ORT 1.31) cũng chạy với ORT 1.31.0 nhưng sẽ không khớp bản DML. Đã kiểm trên Linux CPU với 1.24.4 và 1.31.0; **chưa kiểm trên Windows**. `01_CI_CD.md` (ORT 1.20.1) và `04_AI_SUBSYSTEM` ("1.20+") lỗi thời.
- **Q4 Legal**: EULA `Microsoft.AI.DirectML` §1a cho phép phân phối "in applications and services you develop" chạy trên Windows/Xbox; §3e cấm phát hành độc lập. Cần Legal xác nhận. EULA gói WinML (`requireLicenseAcceptance=true`) chưa đọc.
- **Q5** Ngưỡng §5: đề xuất giữ; selfie CPU ≤ 100 ms sát biên trên Xeon 2,1 GHz → cần số Tier B thật trước khi khóa.
- **Q6** Selfie Multiclass: model card Google ghi "Licensed under Apache License 2.0" (sha256 PDF trong lock) nhưng **xác nhận văn bản vẫn CHƯA có** (issue #6425) → giữ `ship:false`, `dev_only:true`; dataset huấn luyện không công bố (`LicenseRef-Undisclosed`, `commercial_ok: unknown`). Trong schema v1 không có trường `blocked`; trạng thái chặn = `ship:false` + `dev_only:true` + ghi chú.
- **Q7** Công cụ dev-only ghi trong `spikes/ai-bench/requirements.txt` (đều Apache-2.0/MIT/BSD; scikit-image chỉ để lấy ảnh NASA). Crate mới trong workspace: `ort` (MIT/Apache), `ort-sys`, `tract-*` 0.23.11 (MIT/Apache), `image` 0.25, `sha2` 0.10, `libloading`; `cargo deny check` sạch, **không sửa `deny.toml`**. Crate `windows` (DXGI/WinRT) chưa thêm.
- Blocklist driver/precision đề xuất: **chưa có dữ liệu**; mặc định đề xuất: fp32 cho model selfie trên mọi GPU cho tới khi đo fp16 DML; `blocklist` rỗng.
- Việc dở/rủi ro kỹ thuật: (1) VRAM qua DXGI, chọn adapter VRAM lớn nhất, số node theo EP — **chưa viết** (có `SPIKE_DML_DEVICE` thay thế); (2) `winml_probe()` chỉ là stub; (3) đo RAM Windows chưa viết (chỉ `/proc/self/status`); (4) ROI sai lệch ở ảnh tối (11% IOD) cần xử lý ở M03; (5) detector short-range bỏ sót mặt nhỏ; (6) `first_run` đo sau khi đã chạy parity trong cùng tiến trình nên thấp hơn cold thật; "cold process" 3 lần chưa tách tiến trình (đo 3 lần tạo session).
- Doc cần sửa (spec Q2): `04_AI_SUBSYSTEM` §2 (registry mẫu BiSeNet), `02_DEV_ENV_WSL` §10, IMP-AI-006, PROJECT_BRIEF dòng "Models: BiSeNet", `01_CI_CD.md` (ORT_VERSION); cập nhật `contracts/inference-backend.md` §3: input detector `[-1,1]`, landmark/selfie `[0,1]`, landmark ONNX có 3 output (`[1,1,1,1434]`, flag, flag), selfie ra **xác suất đã softmax** (không cần softmax thêm), selfie dùng stretch 256² (không letterbox).
- Chuyển giao: SPEC-M02 (cặp phiên bản, trait `Session`, fallback), M03 (anchor/ROI/NMS đã có test, `mp.rs`), M04 (selfie 6 lớp; fp32 mặc định khi cần IoU≥0,98).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Legal: ___

## 8. Hạng mục kiểm chứng từ quyết định chốt 2026-12-17
- [ ] V-Q3: Kiểm cặp ort/ORT 1.24.4 trên Windows (CPU và DML).
- [ ] V-Q4: Legal xác nhận điều khoản tái phân phối `DirectML.dll` (EULA §1a/§3e) trước SPEC-M02 Approved.
- [ ] V-Q5: Đo selfie CPU ≤ 100 ms và các ngưỡng §5 trên Tier B (Windows) rồi khóa ngưỡng.
- [ ] V-Q6: Legal/PO xác nhận văn bản license weights Selfie Multiclass trước M-Beta (issue #6425); thiếu thì dùng Selfie Segmenter 2 lớp.
- [ ] V-Q8: Đo DirectML trên M-I/M-B/M-A và Windows 10 22H2: latency, parity, VRAM (điều kiện ADR-013); CPU fp32 là mặc định cho tới khi qua.
