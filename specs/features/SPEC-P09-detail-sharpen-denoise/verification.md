---
id: VER-P09
spec: SPEC-P09
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-P09

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-P09-01 | REQ-P09-01, -02 | TC-UNIT-DET-001 | Đạt (Linux, `cargo test -p literaw-core`) | `crates/literaw-core/src/nodes/denoise/atrous.rs` |
| AC-P09-02 | REQ-P09-03 | TC-UNIT-DET-002 | Đạt một phần (Linux, `cargo test -p literaw-core noise_model`): SYN-NOISE tổng hợp 5 mức ISO (a, b) đã biết — ảnh bình thường, ảnh tối (`×0,04`, `×0,12`) và ảnh sáng (`0,50..0,90`) đều thoát fallback nhờ 32 bin theo `√μ` (CHG-0063, `dn-v1.3`), σ(μ) lệch ≤ 15 % tại mọi mức đo, σ đơn điệu theo ISO; phẳng/clip toàn phần/NaN/ảnh nhỏ ⇒ fallback không lỗi; NNLS a, b ≥ 0; cache theo (source hash, impl) vô hiệu hóa mục `dn-v1.2` cũ. **Chưa chạy:** ảnh thật G2 ISO 100/3200/6400/12800 (cần dataset G2). Ghi chú: loại clip xét trên c₂ mọi kênh thay vì giá trị pixel nhiễu (loại theo giá trị nhiễu làm lệch 21 % ở ISO 12800) — chờ duyệt diễn giải REQ-P09-03 | `crates/literaw-core/src/nodes/denoise/noise_model.rs`, `tools/dev/syn_noise.py` |
| AC-P09-03 | REQ-P09-04, -05 | TC-GOLD-DET-001 | **Đạt một phần** (Linux, CPU, `cargo test -p literaw-testkit --test detail`; T-P09-11, SYN-NOISE tổng hợp ISO 6400): σ ước lượng trong ±15 %, PSNR +≥ 3 dB, trung bình patch đổi ≤ 0,5 %, luma 0 / chroma 0 giữ nguyên trong 1e-6 (sai số f32 qua RGB, không bit-identical). std sắc độ xấu nhất còn 4,86 % (yêu cầu ≤ 10 %) với `dn-v1.3` (CHG-0063; `dn-v1.2` còn 4,93 %, `dn-v1.1` còn 6,04 %). Khi nhiễu qua demosaic (`cargo test -p literaw-core --test denoise_demosaic`, không còn `#[ignore]`): ảnh bình thường trung vị / xấu nhất 3,8 / 6,3 % RCD, 2,1 / 5,2 % HQ, 2,3 / 6,9 % M1, 2,3 / 6,0 % M3; ảnh tối ISO 6400 (`×0,12` và `×0,04`, CHG-0063) thoát fallback (4–8 bin hợp lệ) và đạt 48/48 mảng ≤ 10 % ở mọi demosaic (xấu nhất 7,2 %, trước đây 15,4 % với RCD). **Chưa đo:** ảnh thật G2 | `crates/literaw-testkit/tests/detail.rs`, `crates/literaw-core/tests/denoise_demosaic.rs` |
| AC-P09-04 | REQ-P09-06, -10 | TC-INT-DET-001 | Đạt một phần theo CHG-0043 (Linux, CPU, `cargo test -p literaw-core --test detail_preview`; ảnh tổng hợp 512×384, nhiễu ISO 6400). So ở kích thước preview (export thu box 2×2): SSIM L1 0,9977, L2 0,9990 (ngưỡng 0,98); nhiễu qua demosaic, preview và export dùng thuật toán của `auto` (CHG-0055): RCD/HQ L1 0,9910, L2 0,9964, M1/M3 L1 0,9954, L2 0,9977; đối chứng L2: N04N hoặc N10D không đổi theo level cho SSIM thấp hơn mã đúng; N10D bỏ khi σ/2^L < 0,5. **Chưa đo:** 10 ảnh G2 ISO cao thật. **Chưa kiểm:** gợi ý zoom trên UI | `crates/literaw-core/tests/detail_preview.rs` |
| AC-P09-05 | REQ-P09-07, -08, -09 | TC-UNIT-DET-003 | **Chưa đạt** (Linux, `cargo test -p literaw-core --lib sharpen`), đo với Ψ thay thế = OETF sRGB, chưa có DRT v1 (chờ T-P05-03, T-P06-02). Đạt: overshoot ≈ 0,4 ΔL*, mask 100 vùng phẳng ≤ +2 %, g ∈ [¼, 4], NaN an toàn. **Không đạt:** acutance ×1,10 (yêu cầu ×1,25; thử detail = 100 được ×1,22) — test để `#[ignore]` | `crates/literaw-core/src/nodes/sharpen.rs` |
| AC-P09-06 | REQ-P09-11 | TC-UNIT-DET-004 | Đạt (Linux, `cargo test -p literaw-core --test detail_defaults`: RAW 40/1,0/25/0 + chroma 25, N10D chạy; JPEG amount 0 + chroma 0; σ/2^L < 0,5 ⇒ skipped) | `crates/literaw-core/tests/detail_defaults.rs` |
| AC-P09-07 | REQ-P09-12 | TC-INT-DET-002 | Đạt một phần (Linux, `cargo test -p literaw-core --test denoise_resolved`): `mode = ai` không có model hoặc backend lỗi ⇒ bit-identical với classic + cờ `DenoiseFallback::AiUnavailable`. **Chưa làm:** phát đúng 1 event `dev://degraded{reason:"ai_unavailable"}` (cần CHG `SPEC-F04`, Q-P09-06) | `crates/literaw-core/tests/denoise_resolved.rs` |
| AC-P09-08 | REQ-P09-13, -14, -15 | TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-019, TC-GOLD-DET-002 | Đạt một phần — TC-INT-PIPE-005 phần N04N (T-P09-07; Linux, adapter llvmpipe/Vulkan, `cargo test -p literaw-gpu --lib detail`): GPU vs CPU `apply_cpu` ảnh 100×70 có NaN/Inf, L0–L5 (dn-v1.2, CHG-0055), SSIM = 1,0000 mỗi kênh (ngưỡng 0,995); max \|Δ\| tuyến tính f16 3,9e-5, f32 6e-8; ảnh 5×3, 1×7 (mirror khi dilation > ảnh) f32 ≤ 1e-4; đầu ra hữu hạn. Phần N10D (T-P09-09; cùng adapter): GPU vs CPU `apply_cpu_with` với Ψ = DRT v1 + OETF sRGB, ảnh 100×70, 5×3, 1×7, 3 bộ tham số (σ 0,5/1/3; mask 0/3/100): max \|Δ\| tuyến tính ≤ 8,2e-6, SSIM ≥ 0,995 (100×70); xem mask: mask 0 ⇒ m ≡ 1, mask 100 ⇒ phẳng 0, cạnh 1. TC-INT-PIPE-019 và TC-GOLD-DET-002 (T-P09-11; Linux, chỉ CPU, `cargo test -p literaw-testkit --test detail`): NaN/±Inf/âm/đen/bão hoà ⇒ đầu ra hữu hạn, 2 lần bit-identical; R09 khớp baseline 128 điểm (dung sai 1e-4, **chờ Imaging ký**), chưa so ΔE00/SSIM trên ảnh. **Chưa chạy:** ΔE00 (REQ-P09-14) và adapter thật DX12/Windows; TC-INT-PIPE-019 GPU. TC-INT-PIPE-009 phần N04N + N10D, CPU (T-P09-08; Linux, `cargo test -p literaw-core --test detail_order`): ảnh tổng hợp 320×192, tile lõi 64 px + halo đăng ký trong registry vs full-frame ΔE00 max ≤ 0,1; đối chứng halo 0 > 0,1. Chưa chạy: ảnh 61MP/G2, GPU | `crates/literaw-core/tests/detail_order.rs`, `crates/literaw-gpu/src/nodes/detail.rs`, `crates/literaw-gpu/shaders/detail/denoise_atrous.wgsl`, `crates/literaw-gpu/shaders/detail/sharpen.wgsl` |
| AC-P09-09 | REQ-P09-16 | TC-PERF-DET-001 | Bench dựng; chưa đo ngân sách trên GPU thật (llvmpipe: N04N@L2, N10D@L1, ước lượng nhiễu vượt ngân sách; L0 bỏ qua do buffer vượt giới hạn). dn-v1.2 so dn-v1.1 trên llvmpipe: tile export 1024² + halo 196 → 330 ms, L2 176 → 245 ms; VRAM tile tính từ cỡ buffer 150 → 234 MB (CHG-0055) | `crates/literaw-gpu/benches/detail.rs` |
| (contract) | uniform layout | TC-UNIT-DET-005 | Đạt (Linux: naga layout test + scratch-crate unit tests; literaw-core chưa build được trên host do thiếu cmake) | `crates/literaw-gpu/tests/detail_layout.rs` |

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| N04N @L0 24MP (A/B/C) | 12 / 30 / 90 ms | | | |
| N04N @L2 | 1 / 3 / 9 ms | | | |
| Ước lượng nhiễu | ≤ 40 ms | | | |
| N10D @L0 | 4 / 10 / 30 ms | | | |
| Kéo slider → frame p95 | 16 / 33 / 60 ms | | | |
| PSNR · chroma std · halo | +≥ 3 dB · −≥ 90 % · ≤ 3 ΔL* | | | |

## 3. Golden/Ảnh
- TC-GOLD-DET-001/002 — người duyệt Imaging: ___ (baseline `testdata/golden/detail/baseline.csv`, tạo lần đầu ở T-P09-11; tạo lại theo CHG-0047: 58/128 điểm đổi > 1e-4, lệch tối đa 0,0219; tạo lại theo CHG-0055: 127/128 điểm đổi > 1e-4, lệch tối đa 0,0030)
- Spike S-P09-1 (hằng số): k_Y = ___, k_C = ___, g = ___, τ = ___, t = ___; người duyệt: ___
  - **Báo cáo (T-P09-12, 2026-12-20)** — `python3 tools/dev/detail_sweep.py` (stdlib, 512×256, seed 1, ~2 phút; tái hiện toán `apply_cpu`/`apply_cpu_with` theo plan §2.3–2.7, Ψ = DRT v1 + OETF sRGB). Chỉ số TC-GOLD-DET-001 chạy với từng bộ hằng (đổi 1 tham số so với dn-v1.0/sh-v1.0), luma 50/chroma 50/luma_detail 50, nhiễu Poisson-Gauss 5 mức ISO của `syn_noise.py`, mô hình nhiễu = (a, b) mô phỏng. **Giới hạn:** chưa có ảnh thật G2/G3/G4 trong repo ⇒ G2 = SYN-NOISE tổng hợp, G3/G4 = proxy tổng hợp (da: vân ±4 % luma; lá cây: texture xanh 3 thang); chạy lại với `--clean <G2.pfm>` khi có dataset.
  - N04N @ ISO 6400 (ngưỡng: ΔPSNR ≥ +3 dB, C↓ ≥ 90 %, μΔ ≤ 0,5 %): **base k_C = 4 không đạt C↓** — ΔPSNR +11,35 dB, C↓ 87,7 %, μΔ 0,40 %. k_C = 5: +11,67 dB, C↓ 93,1 %, μΔ 0,42 % (đạt); k_C = 6: C↓ 95,5 %, μΔ 0,42 %. h = (1,2; 1,2; 1; 1) cũng đạt (92,3 %) nhưng đổi 2 hằng. C↓ base ≈ 88 % ở mọi ISO 400–12800. k_Y: 3 giữ vân da G3 ≈ nguyên (tex 1,05); k_Y 4 làm mất vân (0,85). g = (1,1,1,1) đẩy μΔ lên 0,74 % (không đạt); g base 0,40 %. r_max 0,5 cân bằng (0,3 ⇒ tex G3 0,89; 0,7 ⇒ 1,22). ISO 12800 base μΔ 0,64 % > 0,5 % (ngoài phạm vi AC, chỉ ISO 6400).
  - Rủi ro thấy được: lá cây G4 có ΔPSNR âm tới ISO 6400 (base −1,23 dB; k_C 5 −1,67 dB) — co chroma xóa texture màu thật khi nhiễu nhỏ hơn biên độ texture; mặc định RAW chroma 25 nhẹ hơn mức đo.
  - LEVEL_NOISE_FACTOR: box 2×2 trên nhiễu trắng đo 0,5016 / 0,2509 / 0,1232 (L1–L3) so 0,5^L ⇒ **giữ 0,5**; nhiễu sau demosaic tương quan ⇒ cần đo lại trên G2 thật sau N04.
  - N10D cạnh REQ-P09-09 (amount 60, radius 1, detail 25): **base không đạt acutance** — ×1,085 (Ψ DRT; ×1,100 với Ψ sRGB của T-P09-05), overshoot 0,42 ΔL*. Đạt ≥ ×1,25 khi tăng k và τ₀: (K_PER_100 2,0; τ₀ 0,04) ×1,271, overshoot 1,33 ΔL*, rộng 2 px; (2,5; 0,02) ×1,271, 1,48 ΔL*, 2 px; (2,5; 0,04) ×1,339, 1,95 ΔL*. τ₁ 0,045 → 0,1 chỉ thêm ≤ 0,02×.
  - Masking (mask 100): mọi t₀ ∈ {0,002; 0,004; 0,008}, t₁ ∈ {0,028; 0,056; 0,1} giữ std vùng phẳng ×1,000 (nhiễu σ 0,0012 và 0,0136); t₁ 0,1 làm acutance cạnh tụt ×1,02 ⇒ **giữ t₀ 0,004, t₁ 0,056**.
  - **CHG-0047 (duyệt 2026-12-24):** đã áp `K_C` 4 → 5, `DENOISE_IMPL` = `dn-v1.1`. Phần sharpen (K_PER_100, TAU0) của đề xuất dưới đây vẫn chờ.
  - **CHG-0055 (duyệt 2026-12-24):** 6 thang sắc độ, `h` theo demosaic, halo 126 px (CHG-0058), `DENOISE_IMPL` = `dn-v1.2`. Số đo trên ảnh thật do phiên chính chạy trước khi merge.
  - **CHG-0063 (duyệt 2026-12-25):** 32 bin ước lượng nhiễu đều theo `√μ`, `DENOISE_IMPL` = `dn-v1.3`, `N04N impl_version` 2 → 3; ảnh tối (`×0,12`, `×0,04`) hết fallback và đạt ≤ 10 % sắc độ ở mọi demosaicer, ảnh bình thường đổi ≤ 0,02 dB, ảnh sáng kém nhất −0,05 dB luma (ISO 400 RCD); baseline R09 không đổi (mô hình cố định). PR Draft chờ phiên chính đo trên ảnh thật.
  - **Đề xuất (ghi tại thời điểm spike T-P09-12):** K_C 4 → 5; K_PER_100 1,5 → 2,0 và TAU0 0,005 → 0,04 (phương án ít halo nhất; thu hẹp dải τ theo detail 0,04–0,085 — nếu muốn giữ dải rộng hơn chọn K_PER_100 2,5, TAU0 0,02); giữ K_Y 3, g = (1; 0,8; 0,5; 0,25), h = (1; 1; 1; 1), R_DETAIL_MAX 0,5, TAU1 0,045, MASK_T0/T1, LEVEL_NOISE_FACTOR 0,5. Các hằng này nằm trong REQ-P09-04/07 (spec Approved) ⇒ khi duyệt cần CHG trên SPEC-P09 + tăng `DENOISE_IMPL`/`SHARPEN_IMPL`, rồi bỏ `#[ignore]` test acutance (T-P09-05).

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.detail.*` mới  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `03-chinh-sua-co-ban#chi-tiet-quang-hoc`  - [ ] Alt xem mask có phím thay thế

## 5. Hiến chương
- [ ] Điều 4.1, 4.3, 4.4, 9 (clean-room), 10 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P09-01…07 đã chốt (CHG-005, CHG-0018); T-P09-08 đã mở khoá (CHG-005).
- Verify / follow-up trước Beta: (1) Spike S-P09-1 (`T-P09-12`) chốt và đóng băng hằng số `DenoiseConsts`/`SharpenConsts` và xác nhận `LEVEL_NOISE_FACTOR` (Q-P09-05); (2) QA/Imaging xác nhận ảnh test cạnh chuẩn halo ≤ 3 ΔL* (Q-P09-03); (3) CHG nhỏ trên `SPEC-F04` bổ sung `DegradeReason::AiUnavailable` cho `dev://degraded` trước khi nối emit IPC ở `T-P09-04` (Q-P09-06); (4) CHG nhỏ trên `SPEC-P02` nâng `halo_sharpen` lên `max(⌈3σ⌉, 4)` khi `mask > 0 ∧ radius < 4/3` (REQ-P09-13).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___
