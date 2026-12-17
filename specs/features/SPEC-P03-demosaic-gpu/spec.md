---
id: SPEC-P03
title: Demosaic GPU (RCD / HQ-Bayer "AMaZE-slot" cho Bayer, Markesteijn 1/3-pass cho X-Trans) + N01 chuẩn hóa black/white + đường tham chiếu CPU
status: Approved
version: 0.2
owner: Imaging/Color Scientist (A/R) · Tech Lead (C, GPU) · QA (C, golden)
refs:
  fr: [FR-001, FR-006, FR-008, FR-029]
  us: [US-001, US-022, US-031]
  nfr: [NFR-001, NFR-002, NFR-004, NFR-005, NFR-018, NFR-023, NFR-025, NFR-034, NFR-038, NFR-039, NFR-061]
  adr: [ADR-004, ADR-005]
  dec: [DEC-019, DEC-023]
  depends: [SPEC-P01, SPEC-P02, SPEC-F02]
---
# SPEC-P03 — Demosaic GPU + N01 + CPU reference

> Thuật ngữ: Concept Clarity §2 (**Scene-referred linear**, **Preview vs Export** — ΔE00 p95 ≤ 1.0 cùng kích thước, **Golden image**), §3 (CPU vs GPU ΔE00 p95 ≤ 0.5). Hiến chương Điều 3 (ngân sách), 4.1–4.4 (float tuyến tính, golden + tham chiếu CPU, không clip ngầm), 8.2 + 9.1 (không GPL/AGPL; clean-room), 10.1 (test-first). Kiến trúc: `02_IMAGE_PIPELINE` §3 (N01, N04), §3.2 (halo), §4 (pyramid dựng sau N04), §6 (tile), §7 (bộ nhớ). Đầu vào: `RawImage` của SPEC-P01 (`contracts/raw_types.rs`). Node & cache: SPEC-P02 (`NodeExec`, `cache_key`, `Quality`, `PathToNodeMap`).

## 1. Bối cảnh & mục tiêu
Mọi điểm ảnh người dùng thấy đều đi qua demosaic. Photographer Việt dùng nhiều **Fujifilm X-Trans** (FR-008 — "không giun/maze") và Bayer (Sony/Canon/Nikon). Demosaic nằm ở **đầu** chuỗi tốn kém (★★ cache) nên quyết định thời gian mở ảnh (NFR-001 < 1,5 s), zoom 1:1 (NFR-005 ≤ 200 ms) và độ sắc nét cuối cùng. Spec này cung cấp:
1. **N01** — chuẩn hóa mosaic `u16` → `f32` (trừ black theo vị trí CFA, chia white, nhân WB tham chiếu as-shot) trên GPU.
2. **N04** — demosaic GPU (wgpu/WGSL compute): **RCD** (Bayer, mặc định), **HQ-Bayer** (khe "AMaZE", chọn thuật toán sau Legal — Q-P03-01), **Markesteijn 1-pass / 3-pass** (X-Trans), **half-size** (superpixel 2×2 Bayer / 3×3 X-Trans) cho mở ảnh nhanh; kèm **mặt nạ clip cảm biến** (kênh A) cho highlight reconstruction (SPEC-P05) và cảnh báo clipping.
3. **Đường tham chiếu CPU** (Rust + rayon) cho từng thuật toán — chuẩn đối chiếu golden và đường fallback khi không có GPU (Hiến chương 4.2).
4. Chạy theo **tile + halo** cho L0/export, **ROI** cho zoom 100%; hủy hợp tác theo pass (REQ-P02-15).

## 2. Phạm vi
- Trong phạm vi:
  - `NodeExec` cho **N01** và **N04** (P02 registry) ở `literaw-core` (CPU ref) và `literaw-gpu` (WGSL).
  - Thuật toán: RCD; HQ-Bayer (ứng viên: AMaZE clean-room *hoặc* Menon 2007 DDFAPD — Q-P03-01); Markesteijn 1-pass & 3-pass; superpixel half-size; xử lý biên ảnh (phản xạ bảo toàn pha CFA); khử màu giả hậu kỳ cố định (median chênh màu 3×3, 1 lần — chỉ X-Trans & HQ-Bayer).
  - Giải quyết `demosaic.method = auto` theo `Quality` + mức zoom (bảng §3 REQ-P03-08).
  - Hợp đồng đầu ra N04: `RGBA16Float`, **camera-native linear** (không WB người dùng, chưa ma trận), 1.0 = mức bão hòa cảm biến theo kênh; A = mặt nạ clip (bitmask kênh R=1,G=2,B=4 mã hóa float).
  - Tile planner (tile 1024² Bayer / 512² X-Trans, halo theo thuật toán), ROI cho viewport 100%, dịch pha CFA theo gốc tile.
  - Hook giai đoạn **H (highlight reconstruction)** ở cuối N04, sau demosaic và trước finalize — thuật toán thuộc SPEC-P05 (`HighlightStage`); vị trí chốt theo DEC-036/CHG-003 (REQ-P02-33…37).
  - Golden + bộ chỉ số artefact (zipper, false color, maze X-Trans), benchmark theo Tier A/B/C (DEC-023), tham chiếu CPU.
- **Ngoài phạm vi (Out of scope):**
  - Decode/mosaic/metadata (P01); WB người dùng, ma trận màu (P04/P05); lens vignetting (N02, P10); TCA (nay ở N17, P10 — CHG-005); denoise cổ điển (N04N, **sau** N04, P09 — CHG-005; N03 bỏ).
  - Dựng preview pyramid L1–L4 từ đầu ra N04 và downsample filter (P11 / IMP-PIPE-006) — P03 chỉ cung cấp L0 (đầy đủ) và ảnh half-size.
  - Demosaic AI (X-Veon ONNX — FR-008 "thử ở v1"), pixel-shift, dual-pixel, Quad-Bayer remosaic, Foveon/CYGM/monochrome (P01 từ chối).
  - DNG **LinearRaw** (đã demosaic sẵn) — cần thay đổi hợp đồng P01 (Q-P03-04); P03 chỉ đặc tả hành vi bỏ qua.
  - Tham số `false_color_suppress 0–3` (có trong 02_PIPELINE, không có trong schema P02) — Q-P03-06.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-P03-01 | Ubiquitous | N01 SHALL tính `m(x,y) = max(0, (v − black[c]) / (white − black[c])) · wb_ref[c]` với `c = cfa.color_at(y,x)`, `black` theo **vị trí CFA** (`black_per_cfa`, 4 hoặc 36 phần tử), `wb_ref` = WB as-shot của P01 (chuẩn hóa G = 1), số học `f32`; không clip trên (giá trị > `wb_ref[c]` được giữ để biết vượt bão hòa). | 02_PIPELINE N01, P01 REQ-P01-02 |
| REQ-P03-02 | Ubiquitous | N04 SHALL xuất ảnh `RGBA16Float` **camera-native linear**: `rgb_out = rgb_demosaic / wb_ref` (gỡ WB tham chiếu), kênh A = bitmask kênh có mẫu CFA ≥ ngưỡng clip `0.995·wb_ref[c]` trong lân cận 3×3 (Bayer) / 3×3 (X-Trans); giá trị không bị kẹp ở 1.0. Giai đoạn H (khi `exposure.hl_reconstruct ≠ off`) chạy trước khi N04 phát output này, dùng kênh A và `wb_ref`; output N04 là kết quả **sau H** (pyramid L1–L4 lấy sau H). | Hiến chương 4.1, 4.3; SPEC-P05 HL; DEC-036, CHG-003 |
| REQ-P03-03 | Ubiquitous | Hệ thống SHALL hiện thực RCD (Bayer) trên GPU và CPU theo đặc tả ý tưởng clean-room `plan.md §3.2` (không đọc/sao chép mã GPL của RawTherapee/darktable/RCD gốc). | FR-001, Hiến chương 9.1, 03_LEARN §0 |
| REQ-P03-04 | Ubiquitous | Hệ thống SHALL hiện thực Markesteijn 1-pass và 3-pass (X-Trans 6×6) trên GPU và CPU theo đặc tả `plan.md §3.4` (hướng nội suy có giới hạn green, chênh màu theo hướng, bản đồ đồng nhất kiểu AHD, chọn hướng tốt nhất, median chênh màu). | FR-008 |
| REQ-P03-05 | Ubiquitous | Hệ thống SHALL có một thuật toán **HQ-Bayer** chất lượng cao hơn RCD (đo bằng CPSNR trên bộ ground-truth §5) cho export/zoom 100%; lựa chọn AMaZE hay Menon-2007 do Legal + Imaging chốt (Q-P03-01) trước Approved. | 02_PIPELINE N04, IMP-GPU-006 |
| REQ-P03-06 | Ubiquitous | Hệ thống SHALL có chế độ **half-size** (superpixel 2×2 Bayer → ½ cạnh; 3×3 X-Trans → ⅓ cạnh, mỗi khối 3×3 chứa 5G/2R/2B) không nội suy, dùng cho frame đầu khi mở ảnh và `Quality::Interactive` khi node thượng nguồn N01–N02 đổi. | 02_PIPELINE §4, NFR-001 |
| REQ-P03-07 | Ubiquitous | Mỗi thuật toán SHALL có **tham chiếu CPU** (Rust, rayon) cùng công thức, cùng thứ tự phép tính, cùng hằng số; GPU vs CPU SHALL đạt ΔE00 (qua phép đo MT-1, SPEC-P04) **mean ≤ 0.3, p95 ≤ 0.5, p99 ≤ 1.0** (Bayer) và **mean ≤ 0.5, p95 ≤ 0.5 ngoài biên cạnh, p99 ≤ 1.5** (X-Trans), nới theo adapter-class (04_GOLDEN §4). | Concept §3, TC-INT-PIPE-001/-002 |
| REQ-P03-08 | Event | WHEN `demosaic.method = auto`, N04 SHALL giải quyết thuật toán: (a) frame đầu mở ảnh → half-size; (b) `Interactive` → RCD / Markesteijn-1; (c) `Settled` với level pyramid ≥ L1 (fit-screen) → RCD / Markesteijn-1; (d) `Settled` với zoom ≥ 100% (L0) hoặc `Export` → HQ-Bayer / Markesteijn-3. Thuật toán đã giải quyết (`algo_resolved`) SHALL nằm trong cache key, không phải chuỗi `"auto"`. | P02 schema `demosaic.method`, REQ-P02-12/16 |
| REQ-P03-09 | Event | WHEN người dùng chọn method cụ thể (`rcd`, `hq`, `markesteijn1`, `markesteijn3`), N04 SHALL dùng đúng thuật toán đó ở mọi Quality trừ frame đầu mở ảnh; IF method không hợp với CFA (vd. `markesteijn3` cho Bayer) THEN SHALL dùng thuật toán tương đương của CFA đó (RCD↔M1, HQ↔M3) và ghi `warn` một lần/phiên. | FR-008 |
| REQ-P03-10 | Ubiquitous | Ở biên ảnh, N01/N04 SHALL mở rộng mosaic bằng **phản xạ bảo toàn pha CFA** (phản xạ theo bội số chu kỳ 2 hoặc 6) để không tạo màu giả ở viền; không đọc ngoài buffer. | Hiến chương 12.1 |
| REQ-P03-11 | Ubiquitous | Kết xuất theo tile với halo `H_algo` (RCD 8, HQ 16, M1 12, M3 24 px — xác minh bằng test §AC-P03-07; cộng halo giai đoạn H theo P05: 0 với `off`/`clip`, ≤ 8 với `opposed`, CHG-003) SHALL cho **vùng lõi bit-identical** với kết xuất toàn ảnh trên cùng adapter; pha CFA của tile SHALL lấy từ `Cfa::shifted(y0, x0)`. | 02_PIPELINE §3.2, §6, TC-INT-PIPE-009 |
| REQ-P03-12 | Event | WHEN zoom ≥ 100% và cache L0 thiếu vùng viewport, N04 SHALL demosaic **chỉ ROI** (viewport + halo gồm halo giai đoạn H, tile 512²) với thuật toán settled; tile đầu tiên hiển thị ≤ 200 ms (Tier B, 24MP) — góp phần NFR-005. | FR-029, NFR-005 |
| REQ-P03-13 | Ubiquitous | Kernel SHALL dùng số học `f32` (không phụ thuộc `shader-f16`), không dùng atomics/subgroup trong demosaic; hai lần chạy cùng adapter SHALL bit-identical; mọi phép chia/tỉ lệ SHALL có `ε` để **không sinh NaN/Inf** với mosaic toàn 0, toàn bão hòa, hoặc nhiễu xen kẽ. | NFR-034, REQ-P02-18, TC-INT-PIPE-019 |
| REQ-P03-14 | Ubiquitous | N04 SHALL kiểm `CancellationToken` giữa các pass và giữa các tile; khi bị hủy SHALL giải phóng texture tạm về pool và trả `ExecError::Cancelled`. | REQ-P02-15 |
| REQ-P03-15 | Unwanted | IF cấp phát texture tạm thất bại (VRAM) THEN N04 SHALL giảm tile (1024→512→256) rồi trả `ExecError::Oom` để scheduler P02 chuyển CPU executor (REQ-P02-17); không panic. | NFR-018, TC-INT-PIPE-015 |
| REQ-P03-16 | Unwanted | IF `RawImage.cfa` không phải Bayer/X-Trans hoặc mosaic rỗng THEN N04 SHALL trả `ExecError::Other("unsupported_cfa")` (P01 đã từ chối — phòng thủ); IF `RawImage.partial = true` THEN SHALL demosaic bình thường và ghi cờ `partial` vào span. | P01 REQ-P01-03 |
| REQ-P03-17 | Ubiquitous | Mỗi lần chạy N01/N04 SHALL tạo span `node{id, algo, level, tiles, ms}` (F06) và đếm byte VRAM tạm (P11 accounting). | REQ-P02-19 |
| REQ-P03-18 | Ubiquitous | Kết quả demosaic SHALL không có artefact "maze/worm" X-Trans: năng lượng phổ tại tần số chu kỳ X-Trans (1/6, 1/3 chu kỳ/px) trên vùng phẳng ≤ ngưỡng §5; không zipper Bayer vượt ngưỡng §5. | FR-008 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-P03-01** (REQ-P03-01) — Given mosaic tổng hợp 64×64 với black theo 4 vị trí (Bayer) và 36 vị trí (X-Trans) khác nhau, white 16383, When chạy N01 GPU và CPU, Then mọi pixel khớp công thức với sai số ≤ 1 ulp f32; pixel `v < black` → 0; `v = white` → `wb_ref[c]`.
  - Kiểm chứng: TC-UNIT-DEMOS-001
- **AC-P03-02** (REQ-P03-02) — Given ảnh đồng màu xám (camera neutral) không bão hòa, When demosaic với mọi thuật toán, Then `rgb_out` ≈ hằng số theo kênh (CV ≤ 0.1%), A = 0; Given vùng có kênh R ≥ clip, Then A có bit R=1 tại vùng đó và giá trị R không bị kẹp.
  - Kiểm chứng: TC-UNIT-DEMOS-002
- **AC-P03-03** (REQ-P03-03, -04, -05, REQ-P03-18) — Given bộ ground-truth GT-24 (24 ảnh RGB tuyến tính ≥ 2MP tự sở hữu, được re-mosaic Bayer RGGB và X-Trans), When demosaic, Then CPSNR (trên vùng trừ viền 16 px) đạt: RCD ≥ 38.0 dB, HQ-Bayer ≥ RCD + 0.3 dB (trung bình bộ), M1 ≥ 35.0 dB, M3 ≥ M1 + 0.5 dB; *ngưỡng tạm, hiệu chỉnh ở T-P03-02 và đóng băng trước Approved*.
  - Kiểm chứng: TC-GOLD-DEMOS-001, -002
- **AC-P03-04** (REQ-P03-18) — Given chart tổng hợp (Siemens star, zone plate, cạnh nghiêng 5°, mảng xám phẳng có nhiễu Poisson-Gauss), When demosaic, Then: chỉ số false color (trung bình |a\*|+|b\*| trên vùng xám có cạnh) ≤ 2.0 (RCD), ≤ 1.5 (HQ, M3); zipper index ≤ 0.02; năng lượng maze X-Trans ≤ 1.5× mức nhiễu nền (M3) và ≤ 2.0× (M1).
  - Kiểm chứng: TC-GOLD-DEMOS-003
- **AC-P03-05** (REQ-P03-07, REQ-P03-13) — Given bộ G2 (30 RAW, 6 hãng + DNG) ở 2MP crop full-res, When chạy GPU (adapter A, D) và CPU, Then ΔE00 (MT-1) Bayer mean ≤ 0.3 / p95 ≤ 0.5 / p99 ≤ 1.0; X-Trans mean ≤ 0.5 / p95 ≤ 0.5 (trừ mask cạnh) / p99 ≤ 1.5; hệ số nới adapter theo 04_GOLDEN §4.
  - Kiểm chứng: TC-INT-PIPE-001, TC-INT-PIPE-002
- **AC-P03-06** (REQ-P03-13) — Given ảnh toàn 0, toàn bão hòa, checkerboard 1-px biên độ cực đại, When demosaic mọi thuật toán, Then 0 NaN/Inf (readback debug); chạy 2 lần cùng adapter → blake3 output bằng nhau.
  - Kiểm chứng: TC-INT-PIPE-019, TC-INT-PIPE-012
- **AC-P03-07** (REQ-P03-10, -11) — Given RAW 61MP (Bayer) và 40MP (X-Trans), When render tile (1024²/512²) vs toàn ảnh (CPU ref), Then vùng lõi bit-identical; ảnh ghép tile vs toàn ảnh ΔE00 max ≤ 0.1 (không seam); proptest tile planner phủ kín, halo ≥ `H_algo`.
  - Kiểm chứng: TC-INT-PIPE-009, TC-UNIT-PIPE-004, TC-UNIT-DEMOS-003
- **AC-P03-08** (REQ-P03-08, -09, -17) — Given method `auto` và chuỗi (mở → kéo lens slider → thả → zoom 100% → export), When quan sát span `node{id:"N04", algo}`, Then thứ tự algo = `halfsize → rcd → rcd → hq → hq` (Bayer) / `halfsize → m1 → m1 → m3 → m3` (X-Trans); cache key khác nhau theo algo; method `markesteijn3` trên Bayer → dùng HQ + 1 `warn`.
  - Kiểm chứng: TC-UNIT-DEMOS-004
- **AC-P03-09** (REQ-P03-06, NFR-001) — Given RAW 24MP Bayer và 26MP X-Trans trên Tier B, When mở ảnh, Then half-size + upload ≤ 12 ms (Bayer) / ≤ 15 ms (X-Trans) GPU (không tính decode); frame half-size có ΔE00 mean ≤ 1.0 so với RCD downscale cùng kích thước (MT-1).
  - Kiểm chứng: TC-PERF-DEMOS-001, TC-INT-PIPE-010
- **AC-P03-10** (REQ-P03-12) — Given zoom 100% vào góc ảnh 24MP chưa có L0, When cuộn tới, Then tile 512² đầu tiên (HQ-Bayer) hiển thị ≤ 200 ms Tier B (e2e, góp phần NFR-005).
  - Kiểm chứng: TC-PERF-DEMOS-002
- **AC-P03-11** (REQ-P03-14, -15) — Given demosaic M3 61MP đang chạy, When hủy, Then dừng ≤ 1 pass (≤ 16 ms ở Tier B với tile 512²) và VRAM tạm trả về pool (counter về mức trước); Given allocator VRAM giả lập lỗi, Then tile giảm 1024→512→256 rồi `Oom` → scheduler chạy CPU, có `dev://degraded`.
  - Kiểm chứng: TC-UNIT-DEMOS-005, TC-INT-PIPE-015
- **AC-P03-12** (REQ-P03-16) — Given `RawImage` X-Trans có `partial=true`, When demosaic, Then thành công, span có `partial=true`; Given `Cfa` không hợp lệ (test injection), Then `ExecError::Other("unsupported_cfa")`, không panic.
  - Kiểm chứng: TC-UNIT-DEMOS-006
- **AC-P03-13** (REQ-P03-07, NFR-034) — Given cùng ảnh trên DX12 và Vulkan (cùng GPU), Then ΔE00 mean ≤ 0.3; WARP/llvmpipe chạy đủ thuật toán (chậm chấp nhận).
  - Kiểm chứng: TC-INT-PIPE-016, TC-INT-PIPE-017
- **AC-P03-14** (§5 ngân sách) — Given Tier A/B/C chuẩn (NFR-025), When chạy criterion 30 lần, Then p95 thời gian GPU mỗi thuật toán ≤ bảng §5; hồi quy > 10% so baseline chặn merge (Hiến chương 3.3).
  - Kiểm chứng: TC-PERF-DEMOS-003

## 5. Ngân sách phi chức năng
Thời gian GPU (timestamp query; fallback đo CPU-side quanh `queue.submit`+`on_submitted_work_done`), p95 của 30 lần, ảnh 24MP Bayer (6000×4000) / 26MP X-Trans (6240×4160), không gồm decode/upload trừ khi ghi rõ. Tier theo NFR-025/DEC-023.

| Chỉ số | Tier A | Tier B (chuẩn) | Tier C | Cách đo | TC |
|---|---|---|---|---|---|
| N01 normalize 24MP | ≤ 0.5 ms | ≤ 1.5 ms | ≤ 6 ms | criterion GPU | TC-PERF-DEMOS-003 |
| Half-size Bayer 24MP (+N01) | ≤ 1 ms | ≤ 3 ms | ≤ 10 ms | criterion | TC-PERF-DEMOS-001 |
| Half-size X-Trans 26MP (+N01) | ≤ 1.5 ms | ≤ 4 ms | ≤ 15 ms | criterion | TC-PERF-DEMOS-001 |
| Upload mosaic 24MP (48 MB) | ≤ 5 ms | ≤ 8 ms | ≤ 25 ms | criterion | TC-PERF-DEMOS-001 |
| RCD 24MP full | ≤ 8 ms | ≤ 20 ms | ≤ 80 ms | criterion | TC-PERF-DEMOS-003 |
| HQ-Bayer 24MP full | ≤ 25 ms | ≤ 60 ms | ≤ 250 ms | criterion | TC-PERF-DEMOS-003 |
| Markesteijn-1 26MP | ≤ 25 ms | ≤ 60 ms | ≤ 250 ms | criterion | TC-PERF-DEMOS-003 |
| Markesteijn-3 26MP | ≤ 90 ms | ≤ 250 ms (FR-008: < 1,2 s) | ≤ 1 200 ms | criterion | TC-PERF-DEMOS-003 |
| ROI tile 512² HQ/M3 (zoom 100%) | ≤ 3 ms | ≤ 8 ms | ≤ 30 ms | criterion | TC-PERF-DEMOS-002 |
| CPU ref RCD 24MP (8 luồng) | — | ≤ 1.2 s | ≤ 3 s | criterion CPU | TC-PERF-DEMOS-004 |
| CPU ref M3 26MP (8 luồng) | — | ≤ 6 s | ≤ 15 s | criterion CPU | TC-PERF-DEMOS-004 |
| VRAM tạm (tile) | Bayer ≤ 48 MB/tile 1024²; X-Trans ≤ 36 MB/tile 512² | | | P11 accounting | TC-UNIT-DEMOS-005 |
| VRAM đầu ra L0 | 8 B/px (RGBA16F): 192 MB @24MP, 482 MB @61MP (cache P02, ngân sách REQ-P02-13) | | | đo wgpu | TC-PERF-DEMOS-003 |
| Độ chính xác GPU vs CPU | ΔE00 p95 ≤ 0.5 (Bayer & X-Trans ngoài cạnh) | | | golden parity | TC-INT-PIPE-001/-002 |
| Hồi quy golden (cùng adapter-class) | Bayer: mean ≤ 0.05, p95 ≤ 0.2, SSIM ≥ 0.999; X-Trans: mean ≤ 0.10, p95 ≤ 0.4, SSIM ≥ 0.998 (04_GOLDEN §4) | | | golden | TC-GOLD-DEMOS-004 |
| Chất lượng (ground-truth) | CPSNR & artefact theo AC-P03-03/-04 | | | golden | TC-GOLD-DEMOS-001…003 |

## 6. UX, i18n, tooltip, hướng dẫn
- Control duy nhất: `demosaic.method` (tier `advanced`) — key đề xuất (đã có trong danh sách chờ P02 `path-to-node §3`): `edit.detail.demosaic_method` + option keys `edit.detail.demosaic_method.option.{auto,rcd,amaze,markesteijn1,markesteijn3}` (4 trường cho control; option chỉ cần `label` + `tooltip_short`). Nội dung tooltip (đề xuất cho Content, vi): "Thuật toán dựng màu từ cảm biến. Tự động: nhanh khi kéo, chất lượng cao khi zoom 100% và xuất. X-Trans (Fujifilm): Markesteijn 3 lượt nét nhất." — en tương ứng.
- Guide anchor: `03-chinh-sua-co-ban#chi-tiet-quang-hoc` (mục mới "Demosaic là gì, khi nào đổi").
- Không có rào chắn thẩm mỹ. A11y: dropdown chuẩn (U03).
- Thông báo `warn` khi method không hợp CFA chỉ ghi log, không hiển thị (tránh làm phiền) — Q-P03-07.

## 7. Dữ liệu & hợp đồng
- `contracts/demosaic_types.rs` — `DemosaicAlgo`, `resolve_algo()`, `DemosaicNode` (N04), `NormalizeNode` (N01), `TilePlan`, `DemosaicOutput`, key ext, CPU ref API.
- `contracts/demosaic_uniforms.wgsl` — layout uniform/binding của mọi kernel P03 (offset, size, align).
- `contracts/golden-manifest.json` — ảnh tham chiếu, recipe, ngưỡng, adapter-class.
- Không thêm trường vào `DevelopParams` (dùng `demosaic.method` sẵn có của P02). Không thêm IPC command.
- Thay đổi P02 đã áp qua CHG-003/-005: `/exposure/hl_reconstruct` → N04 (REQ-P02-33…37; đóng Q-P03-05); N04 `halo` theo algo (RCD 8 / HQ 16 / M1 12 / M3 24) + halo giai đoạn H; N04 không còn nhận đầu vào đã khử nhiễu (denoise chuyển sang N04N sau N04, CHG-005).

## 8. Rủi ro & phụ thuộc
- Phụ thuộc: P01 (`RawImage`, `Cfa::shifted`), P02 (`NodeExec`, cache key, scheduler, golden harness T-P02-12), F02 (`GpuContext`, pool, timestamp — IMP-GPU-001..003), P04 (phép đo MT-1, ma trận cho đo ΔE), P05 (thuật toán HL ở giai đoạn H), P11 (pyramid, tile cache).
- **Rủi ro IP (cao):** RCD/AMaZE chỉ có mã tham chiếu GPL-3 → clean-room bắt buộc (03_LEARN §0), người viết đặc tả ≠ người cài đặt; AMaZE không có bài báo → có thể phải thay bằng Menon 2007 (Q-P03-01).
- **Rủi ro hiệu năng:** M3 nhiều buffer theo hướng (8 hướng) → tile 512²; iGPU băng thông thấp → Tier C có thể vượt — dùng M1 cho settled fit-screen.
- **Rủi ro khác vendor:** FMA/làm tròn khác nhau DX12 vs Vulkan → nới theo adapter-class; tránh phép so sánh ngưỡng cứng trên giá trị gần bằng (dùng `select` có trễ ε).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [x] Q-P03-01 — **HQ-Bayer = AMaZE hay Menon 2007?** AMaZE (E. Martinec) chỉ có mã GPL-3 (RawTherapee), không có bài báo → clean-room khó chứng minh. Đề xuất: hiện thực **Menon–Andriani–Calvagno 2007 (DDFAPD + refining)** từ bài báo IEEE TIP; giữ giá trị enum `amaze` làm **alias "HQ"** hoặc đổi tên enum thành `hq` (thay đổi schema P02 → migration). — Legal + Imaging Lead — trước Review → **Chốt 2026-12-17:** HQ-Bayer = Menon–Andriani–Calvagno 2007 (DDFAPD + refining) clean-room từ bài báo; enum đổi `amaze`→`hq` (schema P02 đã sửa; `amaze` được chấp nhận như alias khi nạp, migrate về `hq`); AMaZE không dùng.
- [x] Q-P03-02 — RCD: mã gốc GPL-3; spec dùng mô tả công khai (README tác giả, RawPedia). Legal xác nhận quy trình clean-room đủ (ghi nhật ký nguồn trong PR). — Legal — S2 → **Chốt 2026-12-17:** RCD clean-room từ mô tả công khai; PR thuật toán phải có mục "Nguồn tham khảo" + nhật ký nguồn; Legal ký ở verification §5.
- [x] Q-P03-03 — Markesteijn: hiện thực trong dcraw/LibRaw (LGPL/CDDL). Spec **không port mã**; chỉ dùng LibRaw `dcraw_process` (X-Trans 3-pass, AHD) làm **oracle test** trong `tools/` (không ship). Xác nhận ADR-004 cho phép dùng `dcraw_process` trong công cụ test. — Tech Lead + Legal — S2 → **Chốt 2026-12-17:** chỉ dùng LibRaw `dcraw_process` làm oracle dev-only trong `tools/` (không ship, không port mã); follow-up xác nhận ADR-004.
- [x] Q-P03-04 — **DNG LinearRaw** (một số DNG điện thoại/Adobe converter) không biểu diễn được trong `RawImage` (chỉ mosaic 1 kênh). Đề xuất P01 v0.2 thêm `RawImage.linear: Option<Arc<[u16]>>` (3 kênh) và `Cfa::None`; P03 bỏ qua N04, N01 chuẩn hóa 3 kênh. — Tech Lead (P01 owner) — S2 → **Chốt 2026-12-17:** P01 v0.2 thêm `RawImage.linear: Option<Arc<[u16]>>` + `Cfa::None`; P03 bỏ qua N04, N01 chuẩn hóa 3 kênh; follow-up SPEC-P01.
- [x] Q-P03-05 — **Vị trí highlight reconstruction**: P02 ánh xạ `/exposure/hl_reconstruct` → N07 (không gian working), nhưng tái tạo đúng cần không gian camera + mặt nạ clip. Đề xuất (cùng SPEC-P05): chạy như **giai đoạn H cuối N04** (camera-native, WB as-shot cố định → cache độc lập WB người dùng); đổi PathToNodeMap qua CHG; N07 halo 4 → 0. — Tech Lead + Imaging — trước Review. **Đã chốt (DEC-036, CHG-003):** giai đoạn H ở cuối N04; `/exposure/hl_reconstruct` → N04; key ext thêm `hl_mode` + `HighlightStage.impl_version`.
- [x] Q-P03-06 — `false_color_suppress 0–3` (02_PIPELINE N04) không có trong schema P02. Spec: median chênh màu **cố định 1 lần** cho X-Trans/HQ, không có control. Nếu cần control → thêm trường schema (P02 v1 chưa đóng băng). — Imaging Lead — S2 → **Chốt 2026-12-17:** median chênh màu cố định 1 lần cho X-Trans/HQ, không có control; không đổi schema.
- [x] Q-P03-07 — Method không hợp CFA: im lặng chuyển tương đương (spec) hay hiển thị toast? — UX — S2 → **Chốt 2026-12-17:** im lặng chuyển tương đương, ghi log cảnh báo 1 lần/phiên, không toast.
- [x] Q-P03-08 — IMP-GPU-005/007 đặt chuẩn "PSNR ≥ 42/40 dB so với LibRaw AHD/X-Trans" — so với **một thuật toán khác** nên không phải chuẩn chất lượng. Spec thay bằng CPSNR ground-truth (AC-P03-03) + so oracle LibRaw chỉ để báo cáo. Cần cập nhật 07-engineering. — QA + Imaging — S2 → **Chốt 2026-12-17:** chất lượng gate bằng CPSNR ground-truth (AC-P03-03); so LibRaw chỉ để báo cáo; follow-up sửa IMP-GPU-005/007.
- [x] Q-P03-09 — Bảng adapter-class 04_GOLDEN §4 (A/B/C/D; GTX 1650 = "C") lệch tên với Tier NFR-025 (GTX 1650 = Tier B). Spec dùng **Tier** cho hiệu năng, **adapter-class** cho dung sai golden; đề nghị QA đổi tên adapter-class thành `AC-dgpu/igpu/legacy/sw`. — QA — S2 → **Chốt 2026-12-17:** dùng Tier cho hiệu năng, adapter-class cho dung sai golden; follow-up QA đổi tên adapter-class thành `AC-dgpu/igpu/legacy/sw`.
- [x] Q-P03-10 — Bộ ground-truth GT-24: cần ảnh tự chụp/CC0 (raw.pixls.us `data-unique` downsample ×4) — **không dùng Kodak/McMaster** khi license chưa rõ. — QA + Test data owner — S2 → **Chốt 2026-12-17:** GT-24 chỉ ảnh tự chụp/CC0 (raw.pixls.us `data-unique` downsample ×4); cấm Kodak/McMaster; license ghi trong T-P03-03.
- [x] Q-P03-11 — N01 kẹp âm → 0 (02_PIPELINE) gây lệch trung bình vùng đen (black bias) ở ISO cao; phương án giữ âm tới demosaic rồi kẹp sau N04 cần đánh giá (ảnh hưởng RCD ratio). Spec giữ kẹp; đo bias ở T-P03-02. — Imaging Lead — S2 → **Chốt 2026-12-17:** giữ kẹp âm N01; đo black bias ở T-P03-02 và ghi vào verification §3, chỉ xem lại nếu bias vượt ngưỡng.
- [x] Q-P03-12 — Chia trách nhiệm pyramid: 02_PIPELINE §4 "pyramid dựng ngay sau N04"; P03 chỉ cấp L0 + half-size, P11 dựng L1–L4. Xác nhận P11 sẽ có spec riêng (spec map chưa có SPEC-P11 trong 04_SPEC_MAP liệt kê). — Tech Lead — S2 → **Chốt 2026-12-17:** P03 chỉ cấp L0 + half-size; P11 dựng L1–L4; follow-up đảm bảo 04_SPEC_MAP có SPEC-P11.
