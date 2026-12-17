---
id: TASKS-R04
spec: SPEC-R04
status: Draft
---
# Tasks — SPEC-R04 (Mắt, răng, môi)

Routing SDD §7.2: toán màu/WGSL/thống kê = Sonnet high (Opus nếu fail 2 lần); IPC/sidecar/UI = Sonnet medium; test từ AC, fixture tổng hợp, i18n = Haiku; BAP, duyệt golden, hiệu chỉnh mặc định = human. **DoD chung:** test trước (TC-ID trong comment); `cargo fmt`, `clippy -D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho GPU (Constitution 4.2); không log toạ độ/thống kê màu/đường dẫn; không ảnh người chưa release trong repo; cập nhật tasks/RTM/verification; không sửa spec Approved. **Chặn bởi:** M04 (`MaskSet` có `sclera`, `iris`, `teeth`, `lip_*`), M03 (`FaceSet`, IOD), P02 CHG-001 (A04→N15), CHG-002 (`face_ref`), R01 T-R01-01 (envelope/schema chung) — làm trước với mask/face giả.

```mermaid
flowchart LR
  01-->02-->03
  02-->04
  02-->05
  03-->06
  04-->06
  05-->06
  06-->07-->08
  06-->09
  07-->10
  08-->10
```

## T-R04-01 — Kiểu tham số, schema, mặc định level, trần (contracts → code)
- **Refs:** REQ-R04-09, REQ-R04-12, REQ-R04-19, contracts/feature_types.rs, contracts/eye_mouth.schema.json
- **Depends:** —
- **Files:** `crates/literaw-retouch/src/features/{params,defaults,caps}.rs`, `crates/literaw-retouch/tests/feature_params.rs`, `tools/gen-contracts/` (đăng ký schema)
- **Mô tả:** Chuyển `EyeEnhanceParams`, `TeethWhitenParams`, `LipColorParams`, `FeatureMetrics`, `level_defaults`, `AUTO_CAP`, `caps::*` thành code (serde + schemars, bytemuck cho `FeatureUniforms`); sinh schema + TS; validate khoảng; `face_ref` bắt buộc.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FEAT-001 (round-trip serde; schema sinh = file contract; ngoài khoảng/thiếu face_ref bị từ chối; `level_defaults(2)` = (20/40/15, 25); `level_defaults(0)` = None)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] `cargo run -p gen-contracts && git diff --exit-code` sạch
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-02 — Thống kê vùng + Frangi + λ mống mắt (CPU tham chiếu) + spike
- **Refs:** REQ-R04-04, REQ-R04-05, REQ-R04-15, feature-color-math.md §2, §3.2, §3.3, plan §6
- **Depends:** T-R04-01
- **Files:** `crates/literaw-retouch/src/features/{stats,vessel}.rs`, `crates/literaw-retouch/tests/feature_stats.rs`, `crates/literaw-retouch/benches/feature_stats.rs`, `crates/literaw-golden/fixtures/syn_features/`
- **Mô tả:** ROI mắt/miệng giảm mẫu ≤ 512; median/MAD/p97 bằng histogram 4096 bin (tất định); Frangi 2 thang trên a; LUT λ 101 giá trị; sinh SYN-EYE/TEETH/LIP tất định từ seed. Spike: Frangi trên Tier C, nhiễu ISO 6400.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FEAT-004 (quan hệ L*≈116·L−16 sai số < 0,6 với C*ab ≤ 15; thống kê tất định giữa 2 lần/2 số luồng), TC-UNIT-EYE-004 (V > 0,5 trên mạch tổng hợp, < 0,2 trên nền)
- **DoD:**
  - [ ] Code + test xanh; bench prepare ≤ 30 ms CPU Tier B/mặt
  - [ ] fmt, clippy -D warnings
  - [ ] Báo cáo spike trong verification.md
- **Trạng thái:** Todo

## T-R04-03 — Lớp `eye_enhance` CPU (lòng trắng, mống mắt, mạch, detail)
- **Refs:** REQ-R04-01, REQ-R04-03, REQ-R04-04, REQ-R04-05, REQ-R04-06, REQ-R04-09, REQ-R04-11, feature-color-math.md §3.1–3.4, §3.7
- **Depends:** T-R04-02
- **Files:** `crates/literaw-retouch/src/features/{eye,gamut}.rs`, `crates/literaw-retouch/tests/feature_eye.rs`
- **Mô tả:** Công thức §3.1–3.4, soft-clip, sàn chroma, bảo vệ catchlight/đồng tử, kẹp 5×5, gamut map; trả `cap_hits`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-EYE-001 (ΔL* đơn điệu, ≤ +12, L*₉₅ ≤ 92 trên lưới 11 × SYN), TC-UNIT-EYE-002 (sàn C*, catchlight bất biến), TC-UNIT-EYE-003 (mống mắt a,b bất biến, đồng tử bất biến, tương phản ≥ 0,85), TC-UNIT-EYE-005 (overshoot ≤ 0,005), TC-UNIT-FEAT-002 (identity từng tham số)
- **DoD:**
  - [ ] Code + test xanh (proptest ≥ 2000 ca)
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-04 — Lớp `teeth_whiten` CPU
- **Refs:** REQ-R04-07, REQ-R04-08, REQ-R04-09, feature-color-math.md §3.5
- **Depends:** T-R04-02
- **Files:** `crates/literaw-retouch/src/features/teeth.rs`, `crates/literaw-retouch/tests/feature_teeth.rs`
- **Mô tả:** Kiểm diện tích teeth/mouth_inner, cổng a* tương đối + erode, soft-clip, sàn b tương đối, không đổi b khi răng đã trung tính/xanh.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-TEETH-001 (L*₉₅ ≤ 92, ΔL* ≤ +10, sàn b*, h_ab ∈ [60°;105°], lợi ΔE00 ≤ 1,0, b* = −1 giữ nguyên, diện tích < 5 % → skip)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-05 — Lớp `lip_color` CPU
- **Refs:** REQ-R04-10, REQ-R04-11, feature-color-math.md §3.6
- **Depends:** T-R04-02
- **Files:** `crates/literaw-retouch/src/features/lip.rs`, `crates/literaw-retouch/tests/feature_lip.rs`
- **Mô tả:** Chroma ×(1 + 0,4·s), Δh ±20°, gloss theo highlight cục bộ; giới hạn `lips_outer ⊕ 0,01·IOD`; gamut map.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-LIP-001 (miền chroma/hue, rò ≤ 1 %, không RGB âm, ΔL gloss ≤ 0,08)
- **DoD:**
  - [ ] Code + test xanh
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-06 — WGSL `features.wgsl` + parity + tích hợp N15 + tile
- **Refs:** REQ-R04-02, REQ-R04-15, REQ-R04-16, REQ-R04-17
- **Depends:** T-R04-03, T-R04-04, T-R04-05
- **Files:** `crates/literaw-gpu/src/kernels/features/{features.wgsl,vesselness.wgsl,mod.rs}`, `crates/literaw-core/src/nodes/retouch/features.rs`, `crates/literaw-gpu/tests/features_parity.rs`, `crates/literaw-retouch/benches/features_gpu.rs`
- **Mô tả:** Một pass/mặt trên ROI; uniforms 64 B; halo; executor N15 sau `skin_tone`; tile vs full; parity với CPU trên 3 adapter-class (WARP/llvmpipe CI).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-FEAT-003 (GPU vs CPU p99 ≤ 2e-4; bit-identical 2 lần), TC-INT-FEAT-001 (2 mặt, face_ref; tile vs full ≤ 0,1), TC-PERF-FEAT-001 (≤ 2 ms/mặt Tier B)
- **DoD:**
  - [ ] Code + test xanh; bench trong budget §5
  - [ ] fmt, clippy -D warnings; `size_of::<FeatureUniforms>() == 64`
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-07 — IPC: `ret_apply_auto` (phần R04), `ret_layer_upsert`, `ret_get_metrics` + FeatureMetrics
- **Refs:** REQ-R04-07, REQ-R04-12, REQ-R04-13, REQ-R04-14, REQ-R04-21, feature-color-math.md §6, §7
- **Depends:** T-R04-06
- **Files:** `src-tauri/src/commands/retouch.rs`, `crates/literaw-retouch/src/features/metrics.rs`, `src-tauri/tests/retouch_features_ipc.rs`
- **Mô tả:** Tạo lớp `auto:true` theo level, qua `GuardrailEngine::limit` (mock identity tới khi có R06); skip reasons; `FeatureMetrics` debounce 150 ms trên crop 384; không log dữ liệu nhạy cảm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FEAT-002 (skip reasons), TC-INT-FEAT-003 (bảng §6.1, không lip_color, limit được gọi, thay thế auto:true), TC-INT-FEAT-004 (metrics + cap_hits), TC-INT-FEAT-005 (0 byte mạng, log sạch)
- **DoD:**
  - [ ] Code + test xanh; contract TS↔Rust sinh lại sạch
  - [ ] fmt, clippy -D warnings
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-08 — UI `FeaturesPanel.svelte` + i18n vi/en + tooltip + "đã chạm trần"
- **Refs:** REQ-R04-19, REQ-R04-20, spec §6
- **Depends:** T-R04-07
- **Files:** `ui/src/lib/panels/retouch/FeaturesPanel.svelte`, `ui/src/lib/panels/retouch/FeaturesPanel.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Slider 3 nhóm (Mắt / Răng / Môi) theo mặt đang chọn; chỉ báo "đã chạm trần" (biểu tượng + văn bản); trước/sau, tắt lớp; key mới §6.2 (vi trước, en cùng PR).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-FEAT-002 (4 trường key, tooltip ≤ 80 ký tự, bàn phím, aria-label NVDA)
- **DoD:**
  - [ ] `pnpm check`, `pnpm test`, `pnpm i18n:check` xanh
  - [ ] Không chuỗi hardcode (lint)
  - [ ] RTM + verification.md cập nhật
- **Trạng thái:** Todo

## T-R04-09 — Golden G3/SYN + bias Monk (báo cáo)
- **Refs:** REQ-R04-15, REQ-R04-16, REQ-R04-18, AC-R04-12, AC-R04-14
- **Depends:** T-R04-06
- **Files:** `crates/literaw-golden/tests/features.rs`, `crates/literaw-golden/recipes/R08_retouch_v1.yaml`, `crates/literaw-golden/bias/features_monk.rs`
- **Mô tả:** Golden level 1–3 (người duyệt Color Scientist — Constitution 4.4); bộ mắt đỏ/cười; báo cáo bias 4 nhóm Monk với CI95 bootstrap, "không đủ dữ liệu" khi n < 30.
- **Routing:** model=haiku · effort=medium · agent=test-writer (golden do human duyệt)
- **Test trước:** TC-GOLD-FEAT-001, TC-GOLD-FEAT-002, TC-GOLD-FEAT-003, TC-GOLD-EYE-001, TC-GOLD-TEETH-001, TC-GOLD-LIP-001
- **DoD:**
  - [ ] Golden mới qua PR riêng, có người duyệt
  - [ ] Báo cáo bias trong verification.md
- **Trạng thái:** Todo

## T-R04-10 — BAP + red-flag checklist + hiệu chỉnh mặc định
- **Refs:** REQ-R04-18, AC-R04-14, spec §6.1, Q3
- **Depends:** T-R04-07, T-R04-08
- **Files:** `docs/08-qa/reports/bap-r04.md` (báo cáo), `crates/literaw-retouch/src/features/defaults.rs` (chỉ hằng số mặc định)
- **Mô tả:** Chạy BAP §4.3 (biến thể mặc định / ×1,5 / tham chiếu retoucher) + checklist "mắt đèn pin, răng trắng xanh"; đề xuất chỉnh `level_defaults`/`AUTO_CAP` (không đổi trần cứng).
- **Routing:** model=human · effort=high · agent=Trend Curator + UX + QA
- **Test trước:** TC-E2E-FEAT-001 (panel ≥ 30 người, tiêu chí Concept §4.3)
- **DoD:**
  - [ ] Báo cáo BAP theo nhóm Monk
  - [ ] PR hằng số có golden mới được duyệt
- **Trạng thái:** Todo
