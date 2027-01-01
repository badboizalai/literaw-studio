---
id: TASKS-P09
spec: SPEC-P09
status: Draft
---
# Tasks — SPEC-P09 Detail (N04N + N10D)

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết **trước** và xanh; `cargo fmt` + `clippy -D warnings`; không `unwrap` ngoài test; WGSL naga validate; hằng số chỉ trong `DenoiseConsts`/`SharpenConsts`; không đọc/chép mã GPL (darktable, RawTherapee) — PR có mục **"Nguồn tham khảo"** (spec này + Starck & Murtagh, Foi et al. 2008); không cập nhật golden để ép xanh; i18n vi+en cùng PR; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`.

**Routing (SDD §7.2):** Opus = toán/thiết kế số học, spike, review; Sonnet = cài đặt CPU/GPU; Haiku = test boilerplate, i18n, bench. Fail 2 lần → nâng model.

Đồ thị phụ thuộc: `01 → {02, 03, 05}`; `02 → 03 → 04`; `{03, 04} → 07`; `05 → 06 → 09`; `07 → 08`; `{08, 09} → 10 → 11`; `{04, 05} → 12`; `11 → 13`; tất cả → 14. Liên spec: **T-P06-02 → T-P09-05**; **T-P03-09 (DemosaicNode N04) → T-P09-08**; **T-P09-04 → M-spec AI denoise (DenoiseBackend)**.

## T-P09-01 — Contracts: `DenoiseParamsGpu`, `SharpenParamsGpu`, `NoiseModel`, khung module
- **Refs:** `contracts/detail_types.rs`, `contracts/detail_uniforms.wgsl`, `contracts/noise_model.schema.json`
- **Depends:** T-P02-01, T-F04-04
- **Files:** `crates/literaw-core/src/nodes/denoise/mod.rs`, `crates/literaw-core/src/nodes/sharpen.rs`, `crates/literaw-gpu/shaders/detail/*.wgsl` (struct), `crates/literaw-gpu/tests/detail_layout.rs`
- **Mô tả:** Kiểu theo contract; size 112 B / 32 B khớp WGSL; schema NoiseModel sinh qua gen-contracts.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-UNIT-DET-005 (size_of + offset naga reflect; schema = contract)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #110)

## T-P09-02 — À trous B3 + biến đổi đối lập + co hệ số (CPU)
- **Refs:** REQ-P09-01, REQ-P09-02, REQ-P09-04, REQ-P09-15, AC-P09-01, plan §2.3, §2.5
- **Depends:** T-P09-01
- **Files:** `crates/literaw-core/src/nodes/denoise/atrous.rs`, tests
- **Mô tả:** Phân rã/tái tạo, biên mirror, `shrink`, NaN → 0.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-DET-001 (identity ≤ 1e-6; O·Oᵀ = I; η_j đo bằng Monte Carlo khớp hằng ± 2 %)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #124)

## T-P09-03 — Ước lượng mô hình nhiễu `estimate_noise` + cache
- **Refs:** REQ-P09-03, AC-P09-02, plan §2.4
- **Depends:** T-P09-02
- **Files:** `crates/literaw-core/src/nodes/denoise/noise_model.rs`, tests, `tools/dev/syn_noise.py` (dev-only)
- **Mô tả:** Bin, Q25, NNLS 2 biến, fallback; script sinh SYN-NOISE.
- **Routing:** model=opus · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DET-002
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #139)

## T-P09-04 — N04N CPU hoàn chỉnh (`DenoiseResolved`, theo level, `DenoiseBackend`, fallback AI)
- **Refs:** REQ-P09-04, REQ-P09-06, REQ-P09-12, plan §2.6, §2.8
- **Depends:** T-P09-03
- **Files:** `crates/literaw-core/src/nodes/denoise/mod.rs`, tests
- **Mô tả:** Tham chiếu CPU theo level L, skipped khi luma = chroma = 0, trait `DenoiseBackend`, trả cờ fallback `ai_unavailable` (để `literaw-app` phát `dev://degraded{reason:"ai_unavailable"}` một lần/session sau CHG `SPEC-F04` — Q-P09-06).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-DET-002 (AI fallback bit-identical với classic)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #141)

## T-P09-05 — N10D CPU (USM luma cảm nhận, Detail, Masking, gain)
- **Refs:** REQ-P09-07, REQ-P09-08, REQ-P09-10, AC-P09-05, plan §2.7
- **Depends:** T-P09-01, T-P06-02, T-P05-03
- **Files:** `crates/literaw-core/src/nodes/sharpen.rs`, tests
- **Mô tả:** Gauss tách được, Sobel, mask liên tục theo `mask`, Ψ⁻¹ từ P06, kẹp gain.
- **Routing:** model=opus · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-DET-003 (halo ≤ 3 ΔL*, rộng ≤ 3 px, acutance +25 %; mask 100 phẳng ≤ +2 %)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** In Progress (PR #144) — chờ T-P05-03/T-P06-02 (Ψ) và quyết định ngưỡng acutance (đo ×1,10)

## T-P09-06 — Mặc định RAW/non-RAW + `SharpenResolved::from_params` theo level
- **Refs:** REQ-P09-10, REQ-P09-11, AC-P09-06
- **Depends:** T-P09-05
- **Files:** `crates/literaw-core/src/nodes/sharpen.rs`, `crates/literaw-core/tests/detail_defaults.rs`
- **Mô tả:** Kiểm tra mặc định từ schema P02 (`default_rgb`), skipped theo σ_L.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-UNIT-DET-004
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #145)

## T-P09-07 — WGSL à trous (tách được, dilation, shared mem) + parity
- **Refs:** REQ-P09-02, REQ-P09-14, plan §2.9
- **Depends:** T-P09-03, T-P09-04
- **Files:** `crates/literaw-gpu/shaders/detail/denoise_atrous.wgsl`, `crates/literaw-gpu/src/nodes/detail.rs`
- **Mô tả:** 8 dispatch + reconstruct; f16 trung gian có cờ chuyển f32.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-005 (phần N04N: GPU vs CPU MT-1, SSIM ≥ 0,995)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #152)

## T-P09-08 — Gắn executor N04N/N10D vào đồ thị (CHG-005) + tile halo
- **Refs:** REQ-P09-01, REQ-P09-06, REQ-P09-13, plan §2.2, §5
- **Depends:** T-P09-07, T-P02-07, T-P03-09
- **Files:** `crates/literaw-core/src/graph/registry.rs`, `crates/literaw-core/tests/detail_order.rs`
- **Mô tả:** Nối executor N04N (sau N04/pyramid, halo 30 đã đăng ký ở T-P02-22) + cache key gồm `NoiseModel` hash; kiểm tra halo tile N10D (`max(⌈3σ⌉, 4)` khi `mask > 0` — ghi chú mở CHG P02 nếu cần cập nhật `halo_sharpen`).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-009 (tile vs full ΔE00 max ≤ 0,1)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #292)

## T-P09-09 — WGSL sharpen + parity + chế độ xem mask (Alt)
- **Refs:** REQ-P09-07, REQ-P09-08, REQ-P09-14
- **Depends:** T-P09-06
- **Files:** `crates/literaw-gpu/shaders/detail/sharpen.wgsl`, `crates/literaw-gpu/src/nodes/detail.rs`
- **Mô tả:** Gauss 2 pass + pass áp; output debug `m` cho xem mask.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PIPE-005 (phần N10D)
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #154)

## T-P09-10 — Preview theo pyramid vs export
- **Refs:** REQ-P09-06, REQ-P09-10, AC-P09-04
- **Depends:** T-P09-08, T-P09-09
- **Files:** `crates/literaw-core/tests/detail_preview.rs`
- **Mô tả:** SSIM preview L1/L2 vs export ≥ 0,98; skipped N10D đúng ngưỡng.
- **Routing:** model=sonnet · effort=low · agent=test-writer
- **Test trước:** TC-INT-DET-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #332)

## T-P09-11 — Golden SYN-NOISE + R09
- **Refs:** REQ-P09-05, REQ-P09-14, REQ-P09-15, AC-P09-03, AC-P09-08
- **Depends:** T-P09-10
- **Files:** `crates/literaw-golden/tests/detail.rs`, `testdata/golden/detail/` (baseline, duyệt Imaging)
- **Mô tả:** PSNR, chroma std, trung bình patch; hồi quy R09; NaN.
- **Routing:** model=sonnet · effort=medium · agent=test-writer
- **Test trước:** TC-GOLD-DET-001, TC-GOLD-DET-002, TC-INT-PIPE-019
- **DoD:** DoD chung + test "Test trước" xanh; baseline Imaging ký.
- **Trạng thái:** In Progress (PR #347; std sắc độ đạt sau CHG-0047, và sau demosaic nhờ CHG-0055; baseline tạo lại theo CHG-0055, chờ Imaging ký)

## T-P09-12 — Spike S-P09-1: chốt hằng số (k_Y, k_C, g, h, r, τ, t, LEVEL_NOISE_FACTOR)
- **Refs:** Q-P09-05, plan §6
- **Depends:** T-P09-04, T-P09-05
- **Files:** `specs/features/SPEC-P09-detail-sharpen-denoise/verification.md` (kết quả), `tools/dev/detail_sweep.py`
- **Mô tả:** Quét tham số trên G2/G3/G4; báo cáo; đề xuất giá trị (không sửa spec — Imaging duyệt).
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** TC-GOLD-DET-001 chạy với từng bộ hằng
- **DoD:** Báo cáo + quyết định Imaging ghi vào verification.
- **Trạng thái:** In Progress (PR #173: công cụ quét + báo cáo trên ảnh tổng hợp; chờ G2/G3/G4 thật và Imaging duyệt hằng số)

## T-P09-13 — Bench N04N/N10D/ước lượng
- **Refs:** REQ-P09-16, AC-P09-09
- **Depends:** T-P09-11
- **Files:** `crates/literaw-gpu/benches/detail.rs`
- **Mô tả:** criterion theo §5; ngưỡng hồi quy 10 %.
- **Routing:** model=haiku · effort=low · agent=test-writer
- **Test trước:** TC-PERF-DET-001
- **DoD:** DoD chung + test "Test trước" xanh.
- **Trạng thái:** Done (PR #376; bench dựng, số đo ngân sách trên GPU thật còn chờ win-run — xem verification.md)

## T-P09-14 — i18n key mới
- **Refs:** spec §6, §9
- **Depends:** T-P09-01, T-P09-02, T-P09-03, T-P09-04, T-P09-05, T-P09-06, T-P09-07, T-P09-08, T-P09-09, T-P09-10, T-P09-11, T-P09-12, T-P09-13, T-F05-02
- **Files:** `locales/vi.json`, `locales/en.json`
- **Mô tả:** Key `edit.detail.{denoise_luma_detail, ai_denoise_strength, zoom_hint, mask_preview}` + tooltip ≤ 80 ký tự + `guide_anchor: "03-chinh-sua-co-ban#chi-tiet-quang-hoc"` (CHG-005 đã áp, không cần soạn CHG).
- **Routing:** model=haiku · effort=low · agent=i18n-translator
- **Test trước:** `pnpm i18n:check` xanh
- **DoD:** DoD chung.
- **Trạng thái:** Done (PR #391)

## T-P09-15 — Dùng cùng mô hình nhiễu cho khử nhiễu màu mặc định
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P09-11, contracts/noise_model.schema.json, contracts/detail_types.rs
- **Depends:** T-P10-20, T-P09-03, T-P09-04, T-P09-07, T-P09-10
- **Files:** `crates/literaw-core/src/{graph/develop.rs,nodes/denoise/noise_model.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Cấp cùng NoiseModel ước lượng từ vùng trung tâm L0, với wb_ref/loại CFA và seed N04 của ảnh, cho preview lẫn export; dùng lại ước lượng theo khóa seed, level scaling và halo của N04N. Dùng N04N CPU có sẵn nếu GPU preview chưa chạy được N04N. Giữ chroma=25 cho RAW và mặc định RGB trong hợp đồng.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DET-002, TC-INT-PIPE-005 và TC-INT-PIPE-010 qua executor preview + export trên RAW nhiễu màu. Chroma mặc định = 25 giảm nhiễu đúng ở cả hai đầu so với chroma=0; kiểm thêm luma/detail khác mặc định, cache và tile 512/1024. Preview khi GPU bật vẫn áp N04N qua backend được chọn và khớp export.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #683)

## T-P09-16 — Áp cùng fallback classic cho lựa chọn AI denoise
- **Refs:** [CHG-0095](../../changes/CHG-0095-v1-executor-full-chain/proposal.md), REQ-P09-12, AC-P09-07, contracts/detail_types.rs
- **Depends:** T-P09-15, T-P09-04, T-M02-04
- **Files:** `crates/literaw-core/src/{graph/develop.rs,graph/registry.rs,nodes/denoise/mod.rs}`, `crates/literaw-app/src/session/open.rs`, `crates/literaw-app/src/export/develop.rs`, `crates/literaw-app/src/ipc/events.rs`, `crates/literaw-gpu/src/develop.rs`, `crates/literaw-core/tests/develop_chain.rs`, `crates/literaw-app/tests/{open_image_ipc,export_job}.rs`
- **Mô tả:** Gọi hợp đồng run_denoise chung của P09. Model/backend thiếu hoặc lỗi dùng cùng classic và tham số luma/chroma cho cả preview/export, báo ai_unavailable một lần trong phiên. Giữ chế độ và strength đã lưu, giữ kiểm tra model của M02; việc cấp backend/model denoise thật thuộc spec AI riêng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** AC-P09-07 và TC-INT-PIPE-010 qua executor preview + export. RAW chế độ AI được nạp từ sidecar, thiếu model hoặc backend fixture báo lỗi; ở mỗi đường kết quả bit-identical với classic tương ứng, preview settled khớp export trong ngưỡng chung, đúng một sự kiện trong phiên và snapshot giữ nguyên.
- **DoD:** Các test đỏ trước khi nối và xanh sau khi nối. Đạt mục Nghiệm thu chung của CHG-0095, fmt/clippy/test xanh và ghi kết quả thực đo vào verification.
- **Trạng thái:** Done (PR #701)
