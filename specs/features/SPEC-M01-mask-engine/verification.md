---
id: VER-M01
spec: SPEC-M01
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M01 (Mask engine & điều chỉnh cục bộ)

> Skeleton. Ô `…` = chưa đo.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-M01-01 | 01, 16 | TC-UNIT-MASK-001, TC-INT-MASK-001 | TC-UNIT-MASK-001 ✅ (T-M01-01: radial dùng khóa `edge`, CHG-0031); TC-INT-MASK-001 ✅ (T-M01-10: lệnh không hợp lệ giữ nguyên paramsVersion và History) | `crates/literaw-core/tests/mask_params.rs`; `cargo test -p literaw-app --test ipc_mask` |
| AC-M01-02 | 02 | TC-UNIT-MASK-002, TC-GOLD-MASK-001 | Một phần (T-M01-04): TC-UNIT-MASK-002 ✅ (orientation 6 + méo, L0–L2 ≤ 0,5 px L0; lệch trục ≤ 0,5 %); TC-GOLD-MASK-001 ✅ (T-M01-15, tổng hợp: orientation 6 + méo, L0–L2, lệch tâm ≤ 0,5 px L0). | `cargo test -p literaw-core --test mask_analytic --test mask_golden` |
| AC-M01-03 | 03, 04, 05 | TC-UNIT-MASK-003, TC-GOLD-MASK-002 | Một phần (T-M01-04): TC-UNIT-MASK-003 ✅ (proptest 5 000 bộ mỗi hình, ≤ 1e-6); TC-GOLD-MASK-002 ✅ (T-M01-15, ramp 4 000 px, −2 EV, bước tối đa 64 mã 16-bit). | `cargo test -p literaw-core --test mask_analytic --test mask_golden` |
| AC-M01-04 | 06, 22 | TC-UNIT-MASK-004 | Một phần (T-M01-04): phần `luminance` ✅; preset zones (REQ-M01-22) … | `cargo test -p literaw-core --test mask_analytic` |
| AC-M01-05 | 07 | TC-UNIT-MASK-005, TC-GOLD-MASK-003 | Một phần (T-M01-04): TC-UNIT-MASK-005 ✅; TC-GOLD-MASK-003 ✅ (T-M01-15, α = 1 trên 5 patch xanh, α = 0 trên 5 patch cam). | `cargo test -p literaw-core --test mask_analytic --test mask_golden` |
| AC-M01-06 | 08, 17 | TC-UNIT-MASK-006, TC-UNIT-MASK-007 | ✅ (T-M01-05): α tâm nét và profile ngang ± 1/1024; L2 so với L0 thu nhỏ p99 = 0 trên khung 3000×2000; erase, thứ tự nét, serde, ROI bit-identical. Riêng trong bbox nét p99 = 0,064 (xem §6) | `cargo test -p literaw-core --test mask_stroke` |
| AC-M01-07 | 09 | TC-UNIT-MASK-008, TC-INT-MASK-002 | Một phần (T-M01-06): TC-UNIT-MASK-008 ✅ (2 test, α phía xanh ≤ 0,05, raster R16 giống từng bit khi đổi exposure/WB, ROI 1 px khớp toàn khung); TC-INT-MASK-002 … | `cargo test -p literaw-core --test mask_auto` |
| AC-M01-08 | 10 | TC-UNIT-MASK-009, TC-GOLD-MASK-004 | Một phần (T-M01-03): TC-UNIT-MASK-009 ✅ (proptest 10 000 bộ); TC-GOLD-MASK-004 ✅ phần CPU (T-M01-15, Intersect radial × luminance khớp công thức ≤ 1e-6). | `cargo test -p literaw-core --test mask_combine --test mask_golden` |
| AC-M01-09 | 11, 12 | TC-UNIT-MASK-010, TC-GOLD-MASK-005 | Một phần (T-M01-03): TC-UNIT-MASK-010 ✅ (độ rộng 10–90 % trong ± 5 %; preview L1–L3 vs export thu nhỏ p99 ≤ 2/255 trên khung 3000 px); TC-GOLD-MASK-005 ✅ (T-M01-15, feather 0/25/50/100, L1–L3 so với L0 thu nhỏ, p99 lớn nhất 0,0003055). | `cargo test -p literaw-core --test mask_combine --test mask_golden` |
| AC-M01-10 | 13 | TC-INT-MASK-003 | Một phần (T-M01-07, T-M01-17). Đạt ở lõi (`literaw-core`): `MaskSource`, `FeatureAnalysisMaskSource` bọc `mask_at` (M04), `eval_ai_component`/`eval_ai_mask` trả α = 0 (kể cả khi mask đảo) + cờ `ai_pending`/`ai_unavailable` không chặn khung hình, `AiMaskTracker` nhận `job://done{kind:"ai.mask"}` (DEC-068) để vẽ lại (5/5 `mask_ai_ref`); bộ kết xuất N14 (`develop_chain n14_late`) áp plane ngay khi `set_feature_analysis` có dữ liệu. Chưa đạt trên app (`literaw-app`): chưa có mã sản phẩm nối tác vụ AI tạo plane cho phiên/ảnh đã đóng và phát `dev://mask-state` với `ai_pending`/`ai_unavailable` (chờ nối IPC M04/M05), nên xuất ảnh vẫn từ chối mask AI đang có hiệu lực (`E_INVALID_ARG`). | `cargo test -p literaw-core --test mask_ai_ref`; `cargo test -p literaw-core --test develop_chain n14_late`; `cargo test -p literaw-app --test export_job mask` |
| AC-M01-11 | 14 | TC-GOLD-MASK-006, TC-INT-PIPE-007, TC-UNIT-MASK-011 | Một phần (T-M01-09). TC-UNIT-MASK-011 ✅ (adjust trung tính, α ≡ 0 và mask tắt giữ nguyên từng bit; thứ tự áp; giới hạn 4 mask nặng ở interactive; dehaze theo airlight và veil dùng chung). TC-GOLD-MASK-006 mới đạt trên dữ liệu tổng hợp: công thức 3 mask khớp tham chiếu độc lập (ΔE00 max 0), WGSL so với CPU với 32 mask từng pixel ΔE00 max 0,00025 trên Vulkan/llvmpipe. Chuỗi có điều chỉnh nặng chưa có đường GPU. T-M01-15: mẫu tổng hợp 3 mask có ΔE00 max = 0 và SSIM = 1. Golden G1/G2 và TC-INT-PIPE-007 chưa đo. T-M01-17: N14 chạy thật trong preview CPU và xuất ảnh, xem §8. | `cargo test -p literaw-core --test n14_local --test mask_golden -- --nocapture` |
| AC-M01-12 | 15 | TC-INT-MASK-004 | TC-INT-MASK-004 ✅ (T-M01-10: 3 nét, undo 2 còn nét 1; 20 lần kéo radial = 1 entry; lệnh rời không gộp; sidecar lưu masks) | `cargo test -p literaw-app --test ipc_mask` |
| AC-M01-13 | 17, 18 | TC-UNIT-MASK-012, TC-INT-MASK-005 | TC-UNIT-MASK-012 ✅ (10 test xanh, T-M01-02); TC-INT-MASK-005 ✅ (T-M01-10: cảnh báo ở 1,6 MiB, từ chối `stroke_budget` ở 2,1 MiB; Gộp nét IoU ≥ 0,99 ở L2, undo khôi phục vector). Gộp nét chưa nhận nét Auto Mask | `cargo test -p literaw-core --test stroke_codec`; fuzz `stroke_decode` 600 s, 221 612 753 lần chạy, 0 panic; `cargo test -p literaw-app --test ipc_mask` |
| AC-M01-14 | 19 | TC-INT-MASK-006 | Đạt trên đường tích hợp CPU N07 → N14. Sau khi làm nóng cache với 8 mask (2 cọ, 2 AI), 50 lần đổi exposure ghi nhận 200 hit và 0 span rasterize; alpha Luminance/Color thay đổi theo ảnh đầu vào. Thêm một dab chỉ rasterize vùng 8×8 px, khớp từng bit với raster toàn tile 64×64; nối điểm vào nét hiện tại cũng khớp từng bit. Chưa kiểm chứng trên đường render desktop/GPU. | `cargo test -p literaw-core --test mask_cache` (3/3) |
| AC-M01-15 | 20 | TC-INT-MASK-007, TC-GOLD-MASK-007 | Một phần (T-M01-08). TC-GOLD-MASK-007 qua bộ xuất thật (T-M01-17, §8): 10 bộ mask, tile 512² và 1024² so toàn khung lệch 0 LSB 16-bit. TC-INT-MASK-007 đạt trên Vulkan/llvmpipe với 200 cấu hình seed cố định, sai số α tuyệt đối lớn nhất 0,000045 (giới hạn 1/1024), cả 200 cặp kết quả giống từng bit. Ba kiểm tra layout Naga đạt. TC-GOLD-MASK-007 đạt phần tổng hợp trên CPU (T-M01-09, CHG-0081): 32 mask sharpen với tile 512 và 1024, cùng clarity/texture/noise/sharpness với tile 512, khớp toàn khung từng bit. **GPU thật (Windows 2026-12-30, commit `e1942428`): `mask_parity` đạt 4/4 test ở cả 5 cấu hình**, TC-INT-MASK-007 200 cấu hình, max \|Δα\| (giới hạn 0,000977): NVIDIA GeForce RTX 5070 Ti Vulkan (driver 621.24) 0,000025 · RTX 5070 Ti DX12 (32.0.16.2124) 0,000025 · AMD Radeon(TM) Graphics iGPU Vulkan (26.12.1) 0,000025 · AMD iGPU DX12 (32.0.21045.35002) 0,000025 · WARP (Microsoft Basic Render Driver, DX12, 10.0.26100.10248) 0,000067; resample L1→L0/L1/L2 = 0,000000; chạy lặp giống từng bit. `mask_layout` 3/3. T-M01-15: N14 CPU trên ảnh tổng hợp 1056×1040 (debug) và 61 MP 9536×6400 (release `--ignored`), cả tile 512² và 1024² trùng bit với toàn khung, ΔE00 max = 0. | `LITERAW_REQUIRE_GPU=1 WGPU_BACKEND=vulkan WGPU_ADAPTER_NAME=llvmpipe cargo test -p literaw-gpu --test mask_layout --test mask_parity -- --nocapture`; `cargo test -p literaw-core --test n14_local --test mask_golden`; `cargo test --release -p literaw-core --test mask_golden -- --ignored --nocapture` |
| AC-M01-16 | 21 | TC-INT-MASK-008, TC-E2E-MASK-001 | Một phần (T-M01-13). TC-INT-MASK-008 đạt (`cargo test -p literaw-app --test mask_overlay`, 5/5): PNG R8 = round(255α) ± 1 (radial, subtract linear, invert, opacity); bật `red`/`bw`/`color_on_bw` không đổi params, sidecar, `paramsVersion` và byte đầu ra N14 CPU (`Quality::Export`, α giả cố định) — chưa chạy export toàn chuỗi. Chưa có: ghép và độ phủ 0,5·α (U04), TC-E2E-MASK-001 trên desktop (T-M01-12/U04). Vitest T-M01-12 kiểm nút overlay, trạng thái aria-pressed và phím O trong Chỉnh sửa/Retouch. Chưa gắn bảng vào canvas thật; protocol còn thiếu CORS cho WebView2. Mask `luminance`/`color`, Auto Mask, `refine.smooth` chưa xuất được overlay (404) tới khi app có pipeline ảnh (T-P11-15); mask AI chưa có plane ⇒ α = 0. | — |
| AC-M01-17 | 23, 08 | TC-E2E-MASK-002, TC-PERF-MASK-001 | Một phần (T-M01-12, T-M01-14, T-M01-15). Vitest kiểm tạo/chọn/đổi tên radial, thêm thành phần cọ với phép Giao, dịch handle bằng phím 1/10 px, đổi tọa độ V → O, pressure giả lập và thứ tự append/end của nét. T-M01-14 đã bổ sung đủ 36 key vi/en (`edit.mask.*`, `edit.mask_adjust.*`, `common.mask.*`, `common.history.mask_*`), mọi `tooltip_short` ≤ 80 ký tự, và mục `#cong-thuc-mask`, `#mask-theo-do-sang`, `#gop-net` trong `05-mask-chinh-cuc-bo.md` (vi/en), đạt `pnpm i18n:check`, `pnpm i18n:gen:check`, `pnpm guide:lint`. Bảng và công cụ chưa gắn vào canvas desktop (T-U04-13, T-P11-20); Lớp cọ (hai vòng r và r·(1−f), Alt = xóa, pressure) và phím `[`/`]`, Shift+`[`/`]` có Vitest; chưa mã nào của app gọi tới. T-M01-15: phần CPU dirty raster + N14 @L2 của TC-PERF-MASK-001 đạt 7,40 ms (`n14_cpu/brush_dirty_raster_and_render_l2`). Chưa chạy luồng E2E (`pnpm e2e` chạy trên CI vì máy cục bộ thiếu `libnspr4.so`), chưa đo FPS hiển thị trên Tier B và chưa thử áp lực/độ trễ bút Windows Ink trong WebView2 (S-M01-1). | `pnpm i18n:check` (0 lỗi); `pnpm guide:lint` (0 lỗi); `pnpm -C ui exec vitest run --configLoader runner`; `cargo bench -p literaw-core --bench n14 -- --noplot` |

## 2. Ngân sách
| Chỉ số | Mục tiêu (Tier B) | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Nét cọ / khung | ≤ 8 ms (p95 khung ≤ 18 ms, ≥ 55 FPS) | CPU dirty raster + N14 @L2: 7,40 ms [6,91–8,15 ms] (chưa gồm hiển thị desktop) | WSL, CPU | Một phần (chưa đo Tier B/FPS) |
| Kéo handle 8 mask | ≤ 33 ms (CPU ref ≤ 250 ms) | CPU ref: 91,39 ms [90,93–91,99 ms] | WSL, CPU | Đạt CPU ref; chưa đo Tier A/B/C (BLK-007) |
| N14 8 mask đơn giản @L2 | ≤ 8 ms (CPU ref ≤ 300 ms) | CPU ref: 78,67 ms [78,36–79,11 ms] · WGSL llvmpipe: 66,03 ms [65,35–66,63 ms] | WSL, CPU / llvmpipe (Vulkan) | Đạt CPU ref; chưa đo GPU thật (BLK-007) |
| N14 8 mask nặng @L2 | ≤ 20 ms (CPU ref ≤ 900 ms) | CPU ref: 4/8 nặng (`interactive`) 275,76 ms [271,17–279,89 ms] · 8/8 nặng (`settled`) 444,12 ms [437,54–451,08 ms] | WSL, CPU | Đạt CPU ref; chưa có đường GPU nặng & Tier A/B/C (BLK-007) |
| Feather pass | ≤ 10 ms (CPU ref ≤ 120 ms) | CPU ref: 4,98 ms [4,94–5,01 ms] | WSL, CPU | Đạt CPU ref; chưa đo GPU thật (BLK-007) |
| Export N14 / tile 1024² | ≤ 8 ms (CPU ref ≤ 250 ms) | CPU ref: 71,25 ms [71,04–71,39 ms] · WGSL llvmpipe: 32,25 ms [31,53–33,18 ms] | WSL, CPU / llvmpipe (Vulkan) | Đạt CPU ref; chưa đo GPU thật (BLK-007) |
| Gộp nét 2 000 nét | ≤ 300 ms (CPU ref ≤ 1,5 s) | CPU ref: 34,36 ms [33,72–34,89 ms] | WSL, CPU | Đạt CPU ref |
| VRAM mask (32 mask) | ≤ 128 MB | … | … | … |
| Sai số α tuyệt đối GPU so với CPU | ≤ 1/1024 | 0,000045 (llvmpipe) · 0,000025 (RTX 5070 Ti và AMD iGPU, Vulkan + DX12) · 0,000067 (WARP DX12), 200 cấu hình | llvmpipe; Windows 2026-12-30 (xem AC-M01-15) | Đạt trên cấu hình đã đo |
| Preview vs export α p99 | ≤ 2/255 | 0,0003055 (lớn nhất qua L1–L3 và feather 0/25/50/100) | WSL, CPU | Đạt trên mẫu tổng hợp |

## 3. Golden/Ảnh
- TC-GOLD-MASK-001…007: fixture tổng hợp sinh trong `crates/literaw-core/tests/mask_golden.rs`; kiểm fingerprint tất định, sai số alpha và ΔE00 so với tham chiếu tùy TC. Imaging Lead chưa ký duyệt.
- Ảnh before/after và bộ ≥ 10 golden G1/G2 chờ bộ ảnh có quyền sử dụng (BLK-002).

## 4. i18n / Tooltip / Guide / A11y
- [x] vi/en đủ key `edit.mask.*`  - [x] tooltip ≤ 80  - [x] guide `05-mask-chinh-cuc-bo#cong-thuc-mask`, `#gop-net`  - [ ] bàn phím/tương phản con trỏ cọ

## 5. Hiến chương
- [ ] 2 không phá hủy (gộp nét hoàn tác được)  - [ ] 3 ngân sách  - [ ] 4.2 CPU tham chiếu + parity  - [ ] 9 clean-room  - [ ] 10 test trước  - [ ] 11 a11y  - [ ] 12 codec không panic

## 6. Vấn đề tồn đọng & ngoại lệ
- Q1 (CHG-0028, DEC-061): kết hợp thành phần nằm **trong** mỗi mask; giữ `mask_envelope` của P02 nguyên trạng (`additionalProperties: true`), còn `mask.schema.json` của M01 tinh chỉnh tương thích. Đã kiểm bằng TC-UNIT-MASK-009, TC-GOLD-MASK-004 và các kiểm tra codec/IPC được ghi ở AC-M01-08, AC-M01-13; chi tiết quyết định tại `spec.md` §7.
- Q4 (CHG-0028): brush rasterize theo level/tile thành R16Unorm, không dùng atlas R8 nửa độ phân giải. TC-UNIT-MASK-006 và TC-GOLD-MASK-007 kiểm sai số/đồng nhất tile và toàn khung; xem AC-M01-06, AC-M01-15. Cần đồng bộ mô tả N14 trong `docs/04-architecture/02_IMAGE_PIPELINE.md` ở đợt tài liệu kế tiếp.
- AC-M01-01: TC-UNIT-MASK-001 kiểm schema/tham số radial; TC-INT-MASK-001 xác nhận lệnh IPC sai bị từ chối mà không đổi paramsVersion hoặc History. Đây là kiểm tra biên dữ liệu và lệnh, chưa chứng minh pipeline ảnh desktop hoàn chỉnh.
- AC-M01-17: key vi/en, giới hạn tooltip, anchor guide và test Vitest đã đạt; bench CPU dirty raster + N14 @L2 là 7,40 ms. Chưa đạt đầy đủ luồng canvas desktop, E2E và FPS Tier B/Windows Ink; xem chi tiết tại hàng AC-M01-17 và §2.
- Ngoại lệ phạm vi: chưa có golden G1/G2 được Imaging Lead duyệt, chưa đo VRAM 32 mask hoặc Tier A/B/C thật; các khoảng trống này không được tính là đạt (BLK-002, BLK-007).
- FTO guided filter (RISK-018): …

- **AC-M01-06, vùng tính p99 (cần Imaging Lead xác nhận):** ngưỡng 2/255 đạt khi tính trên toàn khung; mép nét `r = 5 px` ở L2 lấy mẫu một điểm mỗi pixel nên trong bbox nét p99 = 0,064 (lệch trung bình ≤ 2/255). Muốn đạt trong bbox phải siêu lấy mẫu ở level thô, áp cho cả CPU và WGSL (T-M01-08).
- **Spike S-M01-2 (T-M01-05):** 2 000 nét, 335 509 dab, L2 của 24MP (1500×1000); "64 dab" vẽ lại vùng bẩn 109×77 px. Trung vị (ms), `cargo bench -p literaw-core --bench mask_stroke`, Windows, Ryzen 9 9950X3D, Vulkan. Shader là bản nháp trong bench, S ≡ O (không tính `GeomMap`); đường GPU gồm chia ô trên CPU + upload + dispatch, chưa gồm sinh dab.

| Đường | Toàn khung | 64 dab |
|---|---|---|
| CPU 8 luồng (gồm sinh dab 2,1) | 284 | 6,9 |
| CPU 32 luồng (gồm sinh dab 0,9) | 90,8 | 5,7 |
| Upload R16: RTX 5070 Ti / AMD iGPU 2 CU | 0,22 / 0,55 | 0,07 / 0,09 |
| GPU chia ô: RTX 5070 Ti | 10,7 | 1,6 |
| GPU chia ô: AMD iGPU 2 CU | 244 | 3,0 |

  **Đề xuất:** đường mặc định Tier C là GPU chia ô dab (cùng một đường cho mọi tier); CPU + upload chỉ là fallback khi không có GPU. Trên iGPU, thêm 64 dab nhanh hơn ~2 lần (cộng sinh dab vẫn nhanh hơn); toàn khung gần ngang nhau. Chưa đo trên máy Tier C thật (BLK-007): CPU đo ở đây mạnh hơn Tier C.

- **T-M01-15 (Q9 & phạm vi đo):**
  - Giới hạn 4 mask nặng ở `interactive` giảm thời gian N14 CPU tham chiếu @L2 từ 444,12 ms (`heavy_8_l2`) xuống 275,76 ms (`heavy_4_of_8_l2`, giảm ~38 %); giữ nguyên mốc 4 mask cho tới khi có đường GPU cho điều chỉnh nặng và đo trên máy Tier A/B/C thật (BLK-007).
  - Golden G1/G2 (BLK-002), ký duyệt Imaging Lead, FPS hiển thị desktop và baseline perf CI nằm ngoài môi trường/phạm vi file của T-M01-15.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  Imaging Lead: ___

## 8. T-M01-17 — Mask qua preview và export thật

Máy: WSL, CPU + Vulkan/llvmpipe. Ảnh tổng hợp 1056×544, EXIF 6, crop 75 % và xoay 2°. Preview là CPU L2 `settled`, export là `DevelopTileSource` + `TileExporter`, sRGB 16-bit, không dither. "Trong mask" chỉ tính các pixel bị mask làm đổi. Ảnh không mask cùng cách đo có p95 = 0,52.

| Mask | Tile 512²/1024² so toàn khung | ΔE00 p95 cả ảnh | ΔE00 p95 trong mask | SSIM |
|---|---|---|---|---|
| Linear | 0 LSB | 0,5456 | 0,5805 | 0,999727 |
| Radial | 0 LSB | 0,5175 | 0,5600 | 0,999796 |
| Radial, feather 55 (tính trong tile) | 0 LSB | 0,5139 | 0,5323 | 0,999795 |
| Radial, feather 100 (pass toàn ảnh L2) | 0 LSB | 0,5152 | 0,5299 | 0,999786 |
| Cọ và nét xóa | 0 LSB | 0,5632 | 0,7248 | 0,999716 |
| Cọ Auto Mask, contrast + smooth | 0 LSB | 0,5632 | 0,6190 | 0,999513 |
| Luminance ∩ radial, feather 100 | 0 LSB | 0,5255 | 0,5298 | 0,999474 |
| Color | 0 LSB | 0,5476 | **1,4924** | 0,999415 |
| Plane AI (fixture) | 0 LSB | 0,5226 | 0,7321 | 0,999793 |
| Hai mask chồng nhau: clarity, dehaze ±40, texture, sharpness, noise | 0 LSB | 0,5643 | 0,5467 | 0,999362 |

- App, DNG tổng hợp qua LibRaw (`saved_masks_preview_matches_production_export`): preview so PNG xuất ΔE00 p95 = 0,3474, SSIM = 0,99898; sau khi đổi crop, ROI trong mask p95 = 0,5356, SSIM = 0,999307. Export từ sidecar của ảnh đã đóng chạy qua nhiều tile (`exp_start_production_renders_mask_sidecar_across_tiles`).
- Mask tắt hoặc trung tính giữ ảnh giống từng byte và vẫn đi đường GPU. Mask có hiệu lực chuyển preview sang CPU; chuỗi GPU chưa gọi kernel N14.
- **Color vượt 1,0 trong mask:** mọi pixel lệch nằm trên viền cứng của mảng màu (bên trong mảng không có pixel nào > 1,0). Ở L2 pixel viền là trung bình hai màu nên khóa màu khác trung bình của khóa ở L0. Ngưỡng theo cả ảnh vẫn đạt; test cho phép 2,0 trong mask ở riêng ca này.
- **Câu hỏi mở — Auto Mask trên chi tiết mịn (REQ-M01-09):** với kết cấu 5 % chu kỳ ~16 px và cọ r = 0,08, preview L2 so export có ΔE00 p95 trong mask = 4,34; cùng nét không Auto Mask 0,43; bỏ kết cấu thì cả hai bằng 0,40. Hệ số biên dùng gradient guide ở level render, nên chi tiết chỉ thấy ở L0 chặn cọ khi xuất mà không chặn ở preview. Đây là hành vi của bộ raster T-M01-06/08 (CPU và WGSL giống nhau), test dùng vùng mịn dưới nét này. Cần Imaging Lead chọn level cố định cho gradient (CHG) trước khi sửa.
- Noise cục bộ dùng mô hình nhiễu camera đưa qua WB, ma trận và exposure; bỏ qua độ dốc tone/curve/look.
- Chưa đo: GPU thật, cửa sổ app thật, thời gian và RAM trên ảnh 24/61 MP với bộ kết xuất này.
