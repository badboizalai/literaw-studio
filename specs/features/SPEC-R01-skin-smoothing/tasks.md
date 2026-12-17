---
id: TASKS-R01
spec: SPEC-R01
status: Draft
---
# Tasks — SPEC-R01 (Làm mịn da 4 chế độ)

Routing SDD §7.2: toán ảnh/WGSL/thống kê = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; test từ AC, fixture, i18n = Haiku; BAP, duyệt golden, hiệu chỉnh mặc định = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho kernel GPU (Constitution 4.2); không log toạ độ mặt/thống kê màu da/đường dẫn; không ảnh người chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** M04 (`MaskSet`, `mask_at`), M03 (`FaceSet`), P02 CHG-001 (A04→N15), P11 (pyramid/tile) — làm trước với mask/face giả.

```mermaid
flowchart LR
  01-->02-->03
  02-->04-->05
  02-->06
  04-->08
  05-->08
  06-->08
  03-->09
  08-->09-->10-->11
  06-->07
  10-->12
  09-->12-->13
  10-->14
```

## T-R01-01 — Kiểu tham số, schema lớp, mặc định level (contracts → code)
- **Refs:** REQ-R01-07, REQ-R01-08, REQ-R01-23, contracts/skin_types.rs, contracts/skin_smooth.schema.json
- **Depends:** —
- **Files:** `crates/literaw-retouch/src/skin/{params,defaults}.rs`, `crates/literaw-retouch/tests/skin_params.rs`, `tools/gen-contracts/` (đăng ký schema)
- **Mô tả:** Chuyển `SkinSmoothParams`, `DnbManualParams`, `SkinMetrics`, `level_defaults`, `LEVEL_CAP`, `TRS_MIN` thành code (serde + schemars + bytemuck cho uniforms); sinh `skin_smooth.schema.json` + TS; validate khoảng; migration đọc dạng cũ `algo/smooth 0–1` (plan §5).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-008 (round-trip serde; schema sinh = file contract; giá trị ngoài khoảng bị từ chối; `level_defaults(2, Some(45))` → amount 35; migration `natural` → highpass+dnb)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R01-02 — Gaussian chuẩn hóa có mặt nạ + phân rã dải (CPU tham chiếu) + spike sai số
- **Refs:** REQ-R01-02, REQ-R01-16, skin-common.md §3, plan §6
- **Depends:** T-R01-01
- **Files:** `crates/literaw-retouch/src/skin/{gauss,bands,stats}.rs`, `crates/literaw-retouch/tests/skin_bands.rs`, `crates/literaw-retouch/benches/skin_bands.rs`, `crates/literaw-golden/fixtures/syn_skin/`
- **Mô tả:** NG Gaussian (trực tiếp σ ≤ 4, IIR Young–van Vliet σ > 4), phân rã P/T/M/C, MAD bằng histogram, ROI mặt giảm mẫu; sinh SYN-SKIN tất định. Spike: sai số IIR/tháp ở σ = 200 px.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-001 (tổng dải = L ≤ 1e-6; năng lượng dải theo đa phân giải ≤ 3 %), TC-UNIT-SKIN-002 (đổi giá trị ngoài giá đỡ → B trong da đổi ≤ 1e-5; IIR vs chuẩn ≤ 1 %)
- **DoD:**
  - [ ] Code + test xanh; bench ROI 1024² ≤ 60 ms CPU Tier B
  - [ ] fmt, clippy -D warnings
  - [ ] Báo cáo spike trong verification.md
- **Trạng thái:** Todo

## T-R01-03 — TRS + SkinMetrics (thang 384, ROI má)
- **Refs:** REQ-R01-10, REQ-R01-11, skin-common.md §5, Q1
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/metrics.rs`, `crates/literaw-retouch/tests/skin_metrics.rs`
- **Mô tả:** Crop mặt theo tầng pyramid có W_f ≥ 384, resample Lanczos2, đa giác má từ landmark, TRS, entropy_ratio, chroma_var_ratio, uneven_reduction, mean_dl, mean_dlab, cờ `trs_reliable`. Blocked tới khi DEC TRS (Q1) chốt — có thể code theo định nghĩa spec rồi điều chỉnh hằng số.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-006 (SYN: nhân P với 0,5 → TRS = 0,50 ± 0,01; cùng ảnh ở 3 mức zoom → lệch ≤ 0,01; W_f < 384 → reliable = false)
- **DoD:**
  - [ ] Code + test xanh; ≤ 20 ms CPU mỗi mặt
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R01-04 — Chế độ A (High-pass) + Giữ kết cấu (CPU)
- **Refs:** REQ-R01-01, REQ-R01-03, REQ-R01-04, AC-R01-01, AC-R01-03, AC-R01-04, IMP-RET-001
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/smooth.rs`, `crates/literaw-retouch/tests/skin_mode_a.rs`
- **Mô tả:** ΔL_A với cổng ngoại lai, g_P, ghi pixel identity-tuyệt-đối; giữ a, b.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-RET-001 (mask 0 → bit-identical), TC-UNIT-RET-002 (amount 0 → bit-identical; texture 100 → năng lượng P ≥ 99,5 %), TC-UNIT-SKIN-003 (đơn điệu lưới 11×11), TC-UNIT-SKIN-004 (T giảm 80–88 %, M/C ≤ 2 %, đốm 8σ̂ còn ≥ 60 %)
- **DoD:**
  - [ ] Code + test xanh (proptest identity/đơn điệu)
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R01-05 — Chế độ B (Tách tần số) (CPU)
- **Refs:** REQ-R01-05, REQ-R01-07, AC-R01-04, IMP-RET-002
- **Depends:** T-R01-04
- **Files:** `crates/literaw-retouch/src/skin/smooth.rs`, `crates/literaw-retouch/tests/skin_mode_b.rs`
- **Mô tả:** ΔL_B (w_low, w_high, fs_radius), cổng ngoại lai dải M; kết hợp với C theo REQ-R01-07.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-SKIN-005 (w_low=1: M giảm 70–78 %, T ≤ 2 %, C ≤ 1 %; fs_radius 0,5/2,0 dời năng lượng dải đúng chiều)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R01-06 — Chế độ C (Neutral-gray D&B tự động) + lớp quan sát (CPU)
- **Refs:** REQ-R01-06, REQ-R01-19, REQ-R01-21, AC-R01-05, AC-R01-14, IMP-RET-003
- **Depends:** T-R01-02
- **Files:** `crates/literaw-retouch/src/skin/dnb.rs`, `crates/literaw-retouch/tests/skin_mode_c.rs`
- **Mô tả:** R, D_eff, σ̂_D, ψ, dodge/burn, trung hòa trung bình, làm mượt, kẹp tương đối, w_t; hàm `observe_view` cho FR-096.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-DB-001 (|ΔL̄| ≤ 0,005; |G_s| ≤ min(0,12; 0,25·B1); D thuần nhiễu dưới 0,4σ̂ → ΔL ≈ 0; observe V theo công thức ± 1/255)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R01-07 — Lớp D&B bằng tay `dnb_manual`
- **Refs:** REQ-R01-18, AC-R01-13, Q8
- **Depends:** T-R01-06
- **Files:** `crates/literaw-retouch/src/skin/manual.rs`, `crates/literaw-retouch/tests/skin_dnb_manual.rs`
- **Mô tả:** Cộng dồn dab (định dạng nét SPEC-M01 (đề xuất) — dùng adapter tạm nếu M01 chưa xong), kẹp ±0,15, w_t, `skin_only`; mỗi nét một patch lịch sử.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-GOLD-DB-002 (20 nét chồng: |G_m| ≤ 0,15, bước kề ≤ 0,005; skin_only → ngoài da bit-identical)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo

## T-R01-08 — Kernel WGSL (NG Gauss, A/B/C, recombine) + parity CPU
- **Refs:** REQ-R01-15, REQ-R01-16, AC-R01-11
- **Depends:** T-R01-04, T-R01-05, T-R01-06
- **Files:** `crates/literaw-gpu/src/kernels/skin/{ng_gauss,skin_smooth,dnb}.wgsl`, `crates/literaw-gpu/src/kernels/skin/mod.rs`, `crates/literaw-gpu/tests/skin_parity.rs`
- **Mô tả:** Tháp Gauss chuẩn hóa (vec2 num/den), tile + halo ⌈3σ_T⌉, uniforms 64 B, ghép lại khi chỉ đổi slider.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-SKIN-007 (GPU vs CPU |ΔL| p99 ≤ 2e-4 trên 3 adapter-class; 2 lần chạy bit-identical; size_of uniforms = 64)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget §5 (phần R01 ≤ 8 ms Tier B)
- **Trạng thái:** Todo

## T-R01-09 — Tích hợp N15: ROI mặt, cache dải thô, mask_at, tile export, đa mặt
- **Refs:** REQ-R01-13, REQ-R01-14, REQ-R01-15, AC-R01-09, AC-R01-10
- **Depends:** T-R01-08, T-R01-03
- **Files:** `crates/literaw-core/src/nodes/retouch/{mod,skin}.rs`, `crates/literaw-core/tests/retouch_skin_node.rs`
- **Mô tả:** Executor lớp da theo thứ tự chuẩn, khóa cache (không gồm slider), face_owner, bỏ qua mặt low_confidence/nhỏ, `scale_fallback`, nhánh đo TRS.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (review Opus)
- **Test trước:** TC-INT-SKIN-004 (lý do bỏ qua), TC-INT-SKIN-005 (tile vs full ΔE00 max ≤ 0,1; preview vs export p95 ≤ 1,0; không quầng biên)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] Benchmark trong budget
- **Trạng thái:** Todo

## T-R01-10 — IPC: ret_apply_auto (da), ret_layer_upsert, ret_get_metrics, khôi phục kết cấu, AI vắng
- **Refs:** REQ-R01-08, REQ-R01-11, REQ-R01-12, REQ-R01-20, AC-R01-06, AC-R01-07, AC-R01-08, AC-R01-15, contracts/ipc-retouch-skin.md
- **Depends:** T-R01-09
- **Files:** `crates/literaw-app/src/commands/retouch_skin.rs`, `crates/literaw-app/tests/retouch_skin_ipc.rs`, `ui/src/lib/ipc/bindings.ts` (sinh)
- **Mô tả:** Ánh xạ level/Context Profile → lớp; gom lịch sử; `skipped[]`; `faces: SkinMetrics[]`; mode `ai` → fallback freqsep + info.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-001, TC-INT-SKIN-002, TC-INT-SKIN-003, TC-INT-SKIN-006
- **DoD:**
  - [ ] Code + test xanh; bindings sinh khớp
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R01-11 — UI panel Da (Svelte 5) + i18n vi/en + tooltip + a11y
- **Refs:** REQ-R01-19, REQ-R01-24, AC-R01-14, AC-R01-18, Q7
- **Depends:** T-R01-10
- **Files:** `ui/src/lib/panels/retouch/SkinPanel.svelte`, `ui/src/lib/panels/retouch/SkinPanel.test.ts`, `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/` (mục 06-retouch-da)
- **Mô tả:** Chọn level/chế độ, slider, lớp quan sát, D&B tay (công cụ cọ), nút khôi phục kết cấu; key mới §6.2 (vi trước, en cùng PR).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui; i18n: model=haiku · effort=low · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** TC-E2E-SKIN-002 (key đủ 4 trường, ≤ 80 ký tự, Tab/mũi tên, aria-label), TC-E2E-DB-001, TC-E2E-DB-002
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [ ] i18n vi+en, tooltip key
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R01-12 — Golden + benchmark + riêng tư
- **Refs:** AC-R01-06, AC-R01-10, AC-R01-11, AC-R01-12, AC-R01-19
- **Depends:** T-R01-09, T-R01-10
- **Files:** `crates/literaw-golden/tests/skin.rs`, `crates/literaw-golden/golden/skin/` (PR riêng, người duyệt), `crates/literaw-retouch/benches/skin_e2e.rs`
- **Mô tả:** Golden G3 level 1–3 + từng chế độ (mask golden cache); bench §5; test mạng 0 byte + log sạch.
- **Routing:** model=haiku · effort=medium · agent=test-writer; human: Imaging/Color Scientist duyệt golden
- **Test trước:** TC-GOLD-SKIN-001, TC-GOLD-SKIN-002, TC-GOLD-SKIN-003, TC-GOLD-DB-001, TC-PERF-SKIN-001, TC-PERF-SKIN-002, TC-PERF-SKIN-003, TC-PERF-SKIN-004, TC-INT-SKIN-007
- **DoD:**
  - [ ] Golden được người duyệt (không regenerate để ép xanh)
  - [ ] Benchmark trong budget
- **Trạng thái:** Todo

## T-R01-13 — Đánh giá công bằng Monk + BAP
- **Refs:** REQ-R01-09, REQ-R01-21, REQ-R01-22, AC-R01-16, AC-R01-17, skin-common.md §7, Q5
- **Depends:** T-R01-12
- **Files:** `tools/beauty-eval/src/skin_bias.rs`, `reports/bias-r01-<date>.md`, `specs/features/SPEC-R01-skin-smoothing/verification.md`
- **Mô tả:** Script tính TRS/uneven_reduction/ΔL̄/Δh theo 4 nhóm Monk + CI95 bootstrap; tổ chức BAP (≥ 30 người xem, mù, màn hiệu chuẩn).
- **Routing:** model=sonnet · effort=low · agent=test-writer (script); human: QA + Trend Curator + UX chạy BAP
- **Test trước:** TC-GOLD-SKIN-004, TC-E2E-SKIN-001
- **DoD:**
  - [ ] Báo cáo bias + BAP đính kèm verification.md
  - [ ] Nhóm thiếu dữ liệu ghi rõ, không coi là đạt
- **Trạng thái:** Todo

## T-R01-14 — Khung backend AI (chế độ D) không model
- **Refs:** REQ-R01-20, AC-R01-15
- **Depends:** T-R01-10
- **Files:** `crates/literaw-retouch/src/skin/backend.rs`, `crates/literaw-retouch/tests/skin_backend.rs`
- **Mô tả:** Trait `SkinBackend`, đăng ký qua ModelRegistry/LicenseGate (M02), cờ `retouch_skin_ai` tắt; mock backend cho test.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SKIN-006 (vắng model → ẩn + fallback; mock qua gate → hiện)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
- **Trạng thái:** Todo
