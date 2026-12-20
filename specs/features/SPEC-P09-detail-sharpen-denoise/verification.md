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
| AC-P09-02 | REQ-P09-03 | TC-UNIT-DET-002 | Đạt một phần (Linux, `cargo test -p literaw-core noise_model`): SYN-NOISE tổng hợp 5 mức ISO (a, b) đã biết, σ(μ) lệch tối đa ≈ 6,5 % (ngưỡng 15 %) tại μ ∈ {0,05; 0,2; 0,4; 0,6; 0,85}, σ đơn điệu theo ISO; phẳng/clip toàn phần/NaN/ảnh nhỏ ⇒ fallback không lỗi; NNLS a, b ≥ 0; cache theo (source hash, impl). **Chưa chạy:** ảnh thật G2 ISO 100/3200/6400/12800 (cần dataset G2). Ghi chú: loại clip xét trên c₂ mọi kênh thay vì giá trị pixel nhiễu (loại theo giá trị nhiễu làm lệch 21 % ở ISO 12800) — chờ duyệt diễn giải REQ-P09-03 | `crates/literaw-core/src/nodes/denoise/noise_model.rs`, `tools/dev/syn_noise.py` |
| AC-P09-03 | REQ-P09-04, -05 | TC-GOLD-DET-001 | Chưa chạy | |
| AC-P09-04 | REQ-P09-06, -10 | TC-INT-DET-001 | Chưa chạy | |
| AC-P09-05 | REQ-P09-07, -08, -09 | TC-UNIT-DET-003 | **Chưa đạt** (Linux, `cargo test -p literaw-core --lib sharpen`), đo với Ψ thay thế = OETF sRGB, chưa có DRT v1 (chờ T-P05-03, T-P06-02). Đạt: overshoot ≈ 0,4 ΔL*, mask 100 vùng phẳng ≤ +2 %, g ∈ [¼, 4], NaN an toàn. **Không đạt:** acutance ×1,10 (yêu cầu ×1,25; thử detail = 100 được ×1,22) — test để `#[ignore]` | `crates/literaw-core/src/nodes/sharpen.rs` |
| AC-P09-06 | REQ-P09-11 | TC-UNIT-DET-004 | Đạt (Linux, `cargo test -p literaw-core --test detail_defaults`: RAW 40/1,0/25/0 + chroma 25, N10D chạy; JPEG amount 0 + chroma 0; σ/2^L < 0,5 ⇒ skipped) | `crates/literaw-core/tests/detail_defaults.rs` |
| AC-P09-07 | REQ-P09-12 | TC-INT-DET-002 | Đạt một phần (Linux, `cargo test -p literaw-core --test denoise_resolved`): `mode = ai` không có model hoặc backend lỗi ⇒ bit-identical với classic + cờ `DenoiseFallback::AiUnavailable`. **Chưa làm:** phát đúng 1 event `dev://degraded{reason:"ai_unavailable"}` (cần CHG `SPEC-F04`, Q-P09-06) | `crates/literaw-core/tests/denoise_resolved.rs` |
| AC-P09-08 | REQ-P09-13, -14, -15 | TC-INT-PIPE-005, TC-INT-PIPE-009, TC-INT-PIPE-019, TC-GOLD-DET-002 | Đạt một phần — TC-INT-PIPE-005 phần N04N (T-P09-07; Linux, adapter llvmpipe/Vulkan, `cargo test -p literaw-gpu --lib detail`): GPU vs CPU `apply_cpu` ảnh 100×70 có NaN/Inf, L0–L3, SSIM = 1,0000 mỗi kênh (ngưỡng 0,995); max \|Δ\| tuyến tính f16 3,9e-5, f32 6e-8; ảnh 5×3, 1×7 (mirror khi dilation > ảnh) f32 ≤ 1e-4; đầu ra hữu hạn. Phần N10D (T-P09-09; cùng adapter): GPU vs CPU `apply_cpu_with` với Ψ = DRT v1 + OETF sRGB, ảnh 100×70, 5×3, 1×7, 3 bộ tham số (σ 0,5/1/3; mask 0/3/100): max \|Δ\| tuyến tính ≤ 8,2e-6, SSIM ≥ 0,995 (100×70); xem mask: mask 0 ⇒ m ≡ 1, mask 100 ⇒ phẳng 0, cạnh 1. **Chưa chạy:** ΔE00 (REQ-P09-14) và adapter thật DX12/Windows; TC-INT-PIPE-009/019, TC-GOLD-DET-002 | `crates/literaw-gpu/src/nodes/detail.rs`, `crates/literaw-gpu/shaders/detail/denoise_atrous.wgsl`, `crates/literaw-gpu/shaders/detail/sharpen.wgsl` |
| AC-P09-09 | REQ-P09-16 | TC-PERF-DET-001 | Chưa chạy | |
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
- TC-GOLD-DET-001/002 — người duyệt Imaging: ___
- Spike S-P09-1 (hằng số): k_Y = ___, k_C = ___, g = ___, τ = ___, t = ___; người duyệt: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en `edit.detail.*` mới  - [ ] tooltip ≤ 80 ký tự  - [ ] guide `03-chinh-sua-co-ban#chi-tiet-quang-hoc`  - [ ] Alt xem mask có phím thay thế

## 5. Hiến chương
- [ ] Điều 4.1, 4.3, 4.4, 9 (clean-room), 10 đã đạt

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-P09-01…07 đã chốt (CHG-005, CHG-0018); T-P09-08 đã mở khoá (CHG-005).
- Verify / follow-up trước Beta: (1) Spike S-P09-1 (`T-P09-12`) chốt và đóng băng hằng số `DenoiseConsts`/`SharpenConsts` và xác nhận `LEVEL_NOISE_FACTOR` (Q-P09-05); (2) QA/Imaging xác nhận ảnh test cạnh chuẩn halo ≤ 3 ΔL* (Q-P09-03); (3) CHG nhỏ trên `SPEC-F04` bổ sung `DegradeReason::AiUnavailable` cho `dev://degraded` trước khi nối emit IPC ở `T-P09-04` (Q-P09-06); (4) CHG nhỏ trên `SPEC-P02` nâng `halo_sharpen` lên `max(⌈3σ⌉, 4)` khi `mask > 0 ∧ radius < 4/3` (REQ-P09-13).

## 7. Ký duyệt
QA: ___  Tech Lead: ___  Imaging: ___  PM: ___
