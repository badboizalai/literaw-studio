---
id: REPORT-F03
spec: SPEC-F03
status: Draft
date: 2026-12-20
---
# Báo cáo spike — SPEC-F03 AI runtime (T-F03-08)

Nguồn số đo duy nhất: `verification.md` (§0–§2), `spikes/ai-bench/results/SUMMARY.md` + `results/{win-host,wsl-cpu}/*.json` (56 bản ghi hợp lệ schema), `spikes/ai-bench/WINML_NOTES.md`, CI run 49927213786 (T-F03-03…07, PR #94, #99, #101, #117). Không có số ước lượng: ô chưa đo ghi **KKL** (không kết luận) kèm lý do. Kết luận đưa vào **ADR-013**.

## 1. Tóm tắt
- **Ứng viên mặc định GPU:** **O1 `ort` + ORT DirectML, fp32** (điểm GPU cao nhất 360/500). **Chưa qua đủ Gate** vì M-I, M-B (Tier B), M-A (RTX 3060) và M-10 (Win10 22H2) chưa đo (BLK-007) → theo chốt 2026-12-17 (DEC-052) **mặc định sản phẩm vẫn là O3 ORT CPU fp32** cho tới khi V-Q8 xong.
- **Fallback 1:** **O3 `ort` CPU EP, fp32** (luật §2.6.1: O4 chậm hơn 1,6–2,8×, không đạt điều kiện "≥ 20% nhanh hơn").
- **Fallback 2 (tùy chọn, không bật mặc định):** O4 `tract`.
- **O2 WinML:** không dùng ở 1.0 (luật §2.6.2 + DEC-052); gọi được từ Rust nhưng GPU chạy chính DirectML bên dưới nên không giảm rủi ro DirectML bảo trì; Win10 22H2 KKL.
- **Precision:** fp32 ở mọi tier/EP. fp16 bị chặn trên DirectML (IoU lớp `others` 0,9396–0,9465 < 0,97) và trên CPU (chậm hơn, sai số lớn hơn).
- **Track A (BLK-008):** chuyển đổi TFLite→ONNX **khả thi**: 3/3 model, 0 op tùy biến, parity fp32 ≤ 7,4e-7 IOD / IoU ≥ 0,99994. Luật §2.6.4 không kích hoạt.

## 2. Ma trận quyết định (plan §2.6) — điểm 0–5 × trọng số, tối đa 500
Gate: ✔ đạt · ✘ trượt · **KKL** không kết luận (lý do trong ô). Gate trượt/KKL ⇒ không được làm "mặc định" (vẫn làm fallback được).

| Tiêu chí | Trọng số | Gate | O1 ORT+DML | O2 WinML | O3 ORT CPU | O4 tract |
|---|---|---|---|---|---|---|
| Parity 3 model trên mọi máy bắt buộc | 25 | ✔ | **4** · KKL: fp32 đạt trên RTX 5070 Ti + AMD iGPU (NME 7,44e-7 / 6,57e-7 IOD, IoU ≥ 0,99994); M-I/M-B/M-A/M-10 chưa đo; CI: DML từ chối WARP (`C0262002`) → CPU | **4** · KKL: Path A fp32 đạt trên RTX + AMD iGPU (IoU 0,999942, NME 7,44e-7); Win10 chưa đo | **5** · ✔ đạt trên 3 CPU x86 (Ryzen 9950X3D Win, EPYC CI Win/Linux, Xeon WSL), NME 6,7e-7 IOD, IoU 0,9999 | **5** · ✔ đạt trên Xeon WSL + EPYC CI Linux (NME 7,5e-7, IoU 0,9999); chưa chạy trên Windows |
| Chạy Win10 22H2 (NFR-022) | 15 | ✔ (mặc định) | **4** · KKL: không có máy M-10 (BLK-007) | **2** · KKL: inbox WinML Win10 đóng băng opset cũ (rủi ro từ chối opset 17); Path B `.nuspec` ≥ 18362 nhưng cần EULA | **4** · KKL: chưa chạy Win10 | **4** · KKL: chưa chạy Windows |
| Latency §5 trên Tier B (GPU cho O1/O2, CPU cho O3/O4) | 20 | ✔ (mặc định) | **4** · KKL: M-B GTX 1650 chưa đo. Proxy: RTX p95 face 3,08 / selfie 2,30 ms ✔; AMD 2-CU iGPU face 10,57 ✔, selfie **45,72 ✘** (> 25) | **4** · KKL: như O1 (RTX 2,97 / 2,57 ms; AMD 11,47 / **47,22 ✘**) | **3** · KKL: CPU M-B chưa đo. Face p95 ✔ mọi máy (9,0–21,9 ms ≤ 120); selfie ✔ Ryzen (39,75 / 23,49 ms), **✘ CI EPYC 131,4 ms**, WSL Xeon 108,2 ms | **2** · ✘: selfie p95 249,5 ms (WSL) / 175,8 ms (CI Linux) > 100 |
| VRAM/RAM | 10 | | **3**: VRAM RTX fp32 **+301,03 MB** (vượt 300 MB 1 MB), AMD fp32 +213,76 ✔ | **3**: VRAM giống O1 tới chữ số thứ 6 | **4**: RAM +148–157 MB ✔ (≤ 250) | **5**: RAM +91 MB |
| Kích thước phân phối | 10 | | **3**: 35,9 MB (24% NFR-021) | **3**: Path A 0 B (chỉ Win11), Path B 43,3 MB | **4**: dùng chung DLL ORT với O1 (0 B thêm); bản CPU-only Windows chưa đo | **5**: liên kết tĩnh, không DLL |
| Rủi ro dài hạn | 10 | | **2**: DirectML bảo trì; NuGet ORT-DML dừng ở 1.24.4 | **3**: hướng của Microsoft nhưng GPU vẫn là DirectML; ORT inbox gắn bản OS (1.17.1) | **5** | **3**: một nhà bảo trì, fp16 không dùng được |
| Độ phức tạp tích hợp Rust | 10 | | **4**: cùng API `ort` CPU/GPU | **2**: Path A WinRT (`windows` 0.62, API tensor riêng, không profiling node); Path B cần bootstrap Windows App SDK | **5** | **4** |
| **Tổng (tối đa 500)** | 100 | | **360** | **320** | **425** | **395** |

Kiểm tổng: O1 = 100+60+80+30+30+20+40; O2 = 100+30+80+30+30+30+20; O3 = 125+60+60+40+40+50+50; O4 = 125+60+40+50+50+30+40.

## 3. Áp luật §2.6
1. **Luật 1** — mặc định = backend GPU điểm cao nhất **qua mọi Gate**: O1 (360) > O2 (320) nhưng **không backend GPU nào qua đủ Gate** (cả 3 Gate KKL do BLK-007). ⇒ O1 là *ứng viên*, chưa chốt. Fallback 1 = O3 (O4 không nhanh hơn ≥ 20%; ngược lại chậm 1,6–2,8×).
2. **Luật 2** — O2 không tốt hơn O1 (latency trong nhiễu: RTX selfie p50 2,47 vs 2,11 ms; face 2,78 vs 2,84 ms; VRAM trùng) và Win10 KKL ⇒ O1 giữ vị trí ứng viên; O2 chỉ thử qua feature `winml` trên Win11 sau 1.0, xem lại khi bỏ Win10 hoặc cần ORT > 1.24 (Path B).
3. **Luật 3** — chưa kích hoạt: mọi GPU đã đo đều đạt face pipeline; Tier B KKL. Nếu M-B trượt: Track A CPU-only; face pipeline CPU đã đạt, **selfie CPU phải chạy nền** (CI EPYC p95 131 ms > 100).
4. **Luật 4** — không kích hoạt: Selfie Multiclass chuyển đổi thành công (0 op tùy biến, `ConvTranspose` chuyển thẳng).
5. **Luật 5** — giữ `ship:false`, `dev_only:true` cho cả 2 model (V-Q6 chưa có văn bản Legal).

## 4. Trả lời SQ1–SQ6
| SQ | Trả lời | Bằng chứng |
|---|---|---|
| SQ1 | **Có.** tf2onnx 1.17.0, opset 17, 6/6 ONNX qua `onnx.checker`, 0 op tùy biến. fp32 vs TFLite: NME ≤ 7,2e-7 IOD, IoU ≥ 0,99994 ✔. fp16 vs fp32 (CPU): NME 0,05% IOD, IoU ≥ 0,978 ✔. Chỉ trên **1 ảnh × 8 biến thể, 1 tông da** — chênh NME giữa nhóm tông da KKL (thiếu 60 ảnh, Hiến chương 7.4) | verification §2.1 |
| SQ2 | DML chạy cả 3 model, **0 node rơi CPU** (DML 1/1/1) trên RTX 5070 Ti và AMD iGPU. p95 fp32: RTX face 3,08 / selfie 2,30 ms; AMD face 10,57 / selfie 45,72 ms. VRAM fp32 +301,03 / +213,76 MB. M-I/M-B/M-A/M-10 **KKL** (BLK-007) | verification §2.3 |
| SQ3 | **Gọi được từ Rust: có** (Path A WinRT `windows` 0.62; Path B `ort` nạp ORT 1.28.3 của WindowsAppRuntime 2.7.2). EP thực tế: DirectML (GPU) / CPU. Latency ≈ O1 (RTX face 2,97 / selfie 2,57 ms p95), runtime 0 B (Path A) hoặc 43,3 MB (Path B). **Win10 22H2: KKL** (không có máy) | `WINML_NOTES.md` |
| SQ4 | Cả hai đủ op cho 3 model, parity như nhau. ORT CPU nhanh hơn tract 1,6–2,8× (WSL selfie p50 78 vs 218 ms); tract ít RAM hơn (+91 vs +156 MB), không DLL, fp16 không dùng được | verification §2.3, §0b |
| SQ5 | Runtime ORT-DML 1.24.4 + DirectML 1.15.4 = **35 877 968 B (23,92% của 150 MB)** ✔ NFR-021. Model fp32 21,8 MB / fp16 11,1 MB, tải lazy, ngoài installer | verification §2.5 |
| SQ6 | **0 crash, 0 NaN** trên RTX, AMD iGPU, CPU, WARP, force-fail. fp16 DirectML sai lệch trên **cả 2 hãng** (detector logit max-abs 14,8 / 64,8; selfie `others` IoU 0,9465 / 0,9396) ⇒ chặn fp16, không phải chặn driver. iGPU cũ (Intel) KKL | verification §2.3, §6 |

## 5. Đề xuất cấu hình (đầu vào SPEC-M02)
**Thứ tự fallback:** `DirectMl(dGPU VRAM lớn nhất) → DirectMl(iGPU) → OrtCpu → (Tract, tùy chọn)`; adapter WARP/Microsoft Basic Render bị DML từ chối (`C0262002`) ⇒ bỏ qua DML, xuống CPU luôn.
- Phát hiện: trên AMD 2-CU iGPU, selfie DML p50 44,27 ms **chậm hơn** CPU 4 luồng (22,03 ms) cùng máy ⇒ M02 nên đo nhanh lúc khởi tạo (warm-up) để chọn giữa iGPU và CPU, thay vì luôn ưu tiên iGPU.

**Precision theo tier:**
| Tier | EP | Precision mặc định | Lý do |
|---|---|---|---|
| A/B (dGPU) | DirectML | fp32 | fp16 trượt IoU `others`; fp16 không nhanh hơn face pipeline (2,83 vs 2,84 ms RTX) |
| C (iGPU) | DirectML (nếu thắng CPU) | fp32 | fp16 AMD logit max-abs 64,8, IoU 0,9396 |
| CPU | ORT CPU | fp32 | fp16 chậm hơn 1,2–2,5× (WSL, CI) và sai số lớn hơn (detector max-abs 1,53) |

**Blocklist đề xuất:** precision — fp16 trên DirectML (mọi hãng). Driver — **rỗng** cho NVIDIA `32.0.16.2124` và AMD `32.0.21045.35002` (0 crash/NaN); Intel iGPU, GTX 1650: KKL.

**Phiên bản ghim (DEC-008):** `ort =2.0.0-rc.15` (`default-features=false`, `std`, `load-dynamic`, `api-24`, `directml` trên Windows) + ONNX Runtime **1.24.4** cho CPU và DML (NuGet `Microsoft.ML.OnnxRuntime.DirectML` 1.24.4, sha256 `57e9f11b73437bef7a309496135d4c1f96b1a8e9ddba60013fa27bfc1d788681`) + **DirectML 1.15.4** (`Microsoft.AI.DirectML` 1.15.4, sha256 `4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9`).

**Kết luận WinML:** không dùng ở 1.0. Giữ `backend/winml.rs` làm tham chiếu; Path B (Windows App SDK, ORT 1.28.3) là lối thoát nếu bị khóa ở ORT 1.24 hoặc DirectML ngừng hẳn — cần Legal duyệt EULA và đo trên Win10 22H2 trước.

## 6. Tài liệu cần sửa (spec Q2) — ngoài phạm vi task này, qua CHG/task riêng
- `docs/04-architecture/04_AI_SUBSYSTEM.md` dòng 25: "ONNX Runtime 1.20+" → ORT 1.24.4 + `api-24` (DEC-008).
- `docs/04-architecture/adr/ADR-006-onnx-runtime-directml.md`: thêm "superseded một phần bởi ADR-013" khi ADR-013 được chốt vô điều kiện.
- `docs/03-requirements/02_NFR.md`/spec §5: ngân sách VRAM 300 MB cho 3 model (RTX fp32 đo +301,03 MB) — quyết định nâng ngưỡng hoặc nạp lazy selfie (Câu hỏi mở 2).
- Đã sửa trên `main` (kiểm 2026-12-20): `01_CI_CD.md` `ORT_VERSION 1.24.4`; BiSeNet trong `04_AI_SUBSYSTEM` (DEC-004), IMP-AI-006 (Track A); `contracts/inference-backend.md` §3 cập nhật trong PR này.

## 7. Câu hỏi mở (cho Tech Lead + AI Eng, không tự quyết)
1. Hai GPU Win11 26H2 (RTX 5070 Ti, AMD iGPU) đã qua parity fp32: có đủ để coi điều kiện DEC-052 "DirectML qua gate parity trên GPU thật" là đạt và bật O1 mặc định, hay phải chờ M-I/M-B/M-10 (Gate plan §2.6)? Báo cáo này giữ **chờ**.
2. VRAM +301,03 MB (RTX fp32, 3 model resident) vượt ngưỡng 300 MB 1 MB: nâng ngưỡng spec §5 (Q5 "khóa sau khi có số Tier B") hay yêu cầu M02 nạp lazy selfie?
3. Selfie CPU p95 131 ms trên CI EPYC > 100 ms: chấp nhận chạy nền (DEC-033 cache mask) hay đổi ngân sách CPU?
