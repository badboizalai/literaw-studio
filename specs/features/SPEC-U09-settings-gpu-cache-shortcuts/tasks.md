---
id: TASKS-U09
spec: SPEC-U09
status: Draft
---
# Tasks — SPEC-U09

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`cargo nextest`, `pnpm test`); `cargo fmt`, `clippy -D warnings`, ESLint, `svelte-check` sạch; key i18n vi + en cùng PR; mọi control có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 02 → 03`; `03 → {04, 05, 08, 10}`; `04 → 06`; `{03, 05} → 07`; `{04, 08} → 09`; `{04, 10} → 11`; `{06, 07, 09, 11} → 12 → 13`.

## T-U09-01 — Kiểu `Settings` v2 + sinh schema + migration v1 → v2
- **Refs:** REQ-U09-01, REQ-U09-02, AC-U09-01, `contracts/settings_types.rs`, `contracts/settings.schema.json`
- **Depends:** T-F04-04
- **Files:** `crates/literaw-core/src/settings/{mod.rs,types.rs,migrate.rs}`, `crates/literaw-core/tests/settings_migrate.rs`, `crates/literaw-core/tests/fixtures/settings/*.json`
- **Mô tả:** Fixture v1 từ 06_DATA_MODEL §7; `.v1.bak`; bảng owner theo khối.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SET-001
- **DoD:**
  - [ ] DoD chung; `gen-contracts` diff sạch
- **Trạng thái:** Todo

## T-U09-02 — `SettingsStore`: load lenient từng trường, ghi nguyên tử, `settings://changed{paths}`, `settings_reset`
- **Refs:** REQ-U09-01, REQ-U09-03, REQ-U09-05, AC-U09-01, AC-U09-02
- **Depends:** T-U09-01, T-F06-01
- **Files:** `crates/literaw-core/src/settings/store.rs`, `crates/literaw-app/src/commands/settings.rs`, `crates/literaw-core/tests/settings_store.rs`
- **Mô tả:** Fault injection kill 200 lần; log path trường, không giá trị đường dẫn.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-SET-002, TC-INT-SET-001
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-03 — UI khung: `SettingsPage` + registry mục + tìm kiếm không dấu + chunk lười + `Ctrl+,`
- **Refs:** REQ-U09-04, REQ-U09-06, REQ-U09-07, REQ-U09-26, AC-U09-03, AC-U09-04, AC-U09-05, AC-U09-20, `contracts/settings-sections.md`
- **Depends:** T-U09-02, T-U01-04, T-U01-08, T-F05-06
- **Files:** `ui/src/lib/settings/{SettingsPage.svelte,registry.ts,search.ts,store.svelte.ts}`, `ui/tests/settings/{registry,search}.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Mục không có component không hiện; `Esc` trả focus.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SET-003, TC-UNIT-SET-004
- **DoD:**
  - [ ] DoD chung; bundle chính không chứa mã Cài đặt
- **Trạng thái:** Todo

## T-U09-04 — Mục Chung + Gợi ý & hướng dẫn (ngôn ngữ, giao diện, cỡ chữ, nền vùng ảnh, tooltip, bật lại gợi ý)
- **Refs:** REQ-U09-05, REQ-U09-08, REQ-U09-24, AC-U09-03, AC-U09-06
- **Depends:** T-U09-03, T-F05-13, T-U07-05
- **Files:** `ui/src/lib/settings/sections/{General.svelte,Hints.svelte}`, `ui/tests/settings/general.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Dùng control tooltip của F05; nút "Bật lại gợi ý" gọi API U07.
- **Routing:** model=haiku · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-SET-001, TC-E2E-SET-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-05 — Core: `gpu_list_adapters` (DXGI + wgpu, tier, blocklist, WARP)
- **Refs:** REQ-U09-09, AC-U09-07, `contracts/ipc-settings.md`
- **Depends:** T-U09-02, T-P11-06
- **Files:** `crates/literaw-gpu/src/adapters.rs`, `crates/literaw-gpu/tests/adapters.rs`, `crates/literaw-app/src/commands/gpu.rs`
- **Mô tả:** Tier theo bảng NFR-025/P11; adapter bị chặn có `blockedReason` key i18n.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SET-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-06 — Mục Hiệu năng (chất lượng preview, luồng, số ảnh mở) + gợi ý RAM/VRAM
- **Refs:** REQ-U09-14, AC-U09-11
- **Depends:** T-U09-04, T-P11-03
- **Files:** `ui/src/lib/settings/sections/Performance.svelte`, `ui/tests/settings/performance.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Control khai key ở P11; U09 chỉ đặt bố cục + gợi ý.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-INT-SET-006, TC-PERF-SET-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-07 — Đổi GPU nóng: job `gpu.switch`, rollback, cờ `pending_switch` + safe mode, AI theo pipeline + UI chọn adapter
- **Refs:** REQ-U09-09, REQ-U09-10, REQ-U09-11, REQ-U09-12, REQ-U09-13, AC-U09-07, AC-U09-08, AC-U09-09, AC-U09-10
- **Depends:** T-U09-05, T-U09-03, T-P11-14, T-M02-06, T-F06-08
- **Files:** `crates/literaw-app/src/gpu_switch.rs`, `crates/literaw-app/tests/gpu_switch.rs`, `ui/src/lib/settings/sections/GpuPicker.svelte`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Chờ Q-U09-02/-03; timeout 5 s; tạm dừng hàng đợi U08 nếu có.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SET-003, TC-INT-SET-004, TC-INT-SET-005, TC-PERF-SET-001
- **DoD:**
  - [ ] DoD chung; số đo ma trận GPU vào verification
- **Trạng thái:** Todo

## T-U09-08 — Core: `cache_stats`, `app_clear_cache` mở rộng (job), giới hạn cache theo DEC-114
- **Refs:** REQ-U09-15, REQ-U09-16, REQ-U09-17, AC-U09-12, AC-U09-13
- **Depends:** T-U09-02, T-U02-06, T-M02-10
- **Files:** `crates/literaw-app/src/commands/storage.rs`, `crates/literaw-app/tests/cache_stats.rs`
- **Mô tả:** Ước tính tức thì + quét nền; hash sidecar/preset/model trước-sau trong test.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-SET-007, TC-INT-SET-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-09 — `paths_move` (copy → verify → switch → delete, hủy, Unicode/ổ mạng) + mục Bộ nhớ đệm & lưu trữ
- **Refs:** REQ-U09-15, REQ-U09-17, REQ-U09-18, REQ-U09-19, AC-U09-12, AC-U09-14, AC-U09-15
- **Depends:** T-U09-08, T-U09-04
- **Files:** `crates/literaw-app/src/storage/move_dir.rs`, `crates/literaw-app/tests/move_dir.rs`, `ui/src/lib/settings/sections/Storage.svelte`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Kiểm dung lượng × 1,1; khóa ghi cache trong lúc chuyển; sidecar chỉ đọc + tùy chọn dự phòng (nếu P13 có).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-SET-009, TC-UNIT-SET-005, TC-E2E-SET-004
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-10 — Phím tắt thuần: lớp preset + overrides, xung đột, phím dành riêng, nhập/xuất
- **Refs:** REQ-U09-20, REQ-U09-21, REQ-U09-22, REQ-U09-23, AC-U09-16, AC-U09-17, AC-U09-18, `contracts/shortcuts.lightroom.json`
- **Depends:** T-U09-03, T-U01-04
- **Files:** `ui/src/lib/settings/shortcuts/{overrides.ts,conflicts.ts,io.ts}`, `ui/tests/settings/shortcuts.test.ts`
- **Mô tả:** Cùng luật phạm vi U01; cần `applyOverrides` (ghi chú CHG U01 nếu cần).
- **Routing:** model=haiku · effort=medium · agent=test-writer (test) → model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-SET-006, TC-UNIT-SET-007, TC-UNIT-SET-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-11 — UI mục Phím tắt: danh sách + tìm, `KeyCapture` IME-safe, hộp xung đột, chọn bộ, đặt lại
- **Refs:** REQ-U09-20, REQ-U09-21, REQ-U09-22, REQ-U09-24, AC-U09-16, AC-U09-17, AC-U09-19
- **Depends:** T-U09-10, T-U09-04
- **Files:** `ui/src/lib/settings/sections/Shortcuts.svelte`, `ui/src/lib/settings/shortcuts/KeyCapture.svelte`, `ui/tests/settings/keycapture.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Bảng tra U01 cập nhật ngay; SR đọc "Nhấn tổ hợp phím, Esc để hủy".
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-SET-005, TC-E2E-SET-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U09-12 — Nội dung vi/en + tool-leaf 4 trường + anchor guide 11/12
- **Refs:** REQ-U09-24, AC-U09-19
- **Depends:** T-U09-06, T-U09-07, T-U09-09, T-U09-11
- **Files:** `locales/vi.json`, `locales/en.json`, `docs/05-ux/user-guide/vi/11-phim-tat.md`, `docs/05-ux/user-guide/vi/12-cau-hoi-thuong-gap.md`
- **Mô tả:** UX Lead viết vi; i18n-translator en.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator
- **Test trước:** TC-E2E-SET-007
- **DoD:**
  - [ ] `i18n:check` xanh
- **Trạng thái:** Todo

## T-U09-13 — E2E + perf + a11y + verification + RTM + CHG đề xuất (06 §7, 05_API §3, U01 overrides, M02 adapter)
- **Refs:** AC-U09-01…20, Q-U09-01…08
- **Depends:** T-U09-12
- **Files:** `e2e/settings/*.spec.ts`, `tools/bench/settings/**`, `specs/features/SPEC-U09-settings-gpu-cache-shortcuts/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Ma trận GPU (NVIDIA/AMD/Intel + máy 2 GPU); Opus review.
- **Routing:** model=haiku · effort=medium · agent=test-writer + model=opus · effort=high · agent=reviewer
- **Test trước:** TC-E2E-019, TC-E2E-SET-001…007, TC-PERF-SET-003, TC-E2E-013, TC-E2E-014, TC-E2E-016, TC-E2E-018, TC-E2E-021
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng; số đo vào verification
- **Trạng thái:** Todo
