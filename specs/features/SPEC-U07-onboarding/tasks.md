---
id: TASKS-U07
spec: SPEC-U07
status: Draft
---
# Tasks — SPEC-U07

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`, `cargo nextest` nếu Rust); ESLint, `svelte-check`, `cargo fmt`, `clippy -D warnings` sạch; key i18n vi + en cùng PR; mọi control có `ToolKey` 4 trường; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → {02, 03}`; `{02, 03} → 04 → 05 → 06`; `04 → 07 → 08`; `04 → 09`; `{06, 08, 09} → 10 → 11`.

## T-U07-01 — Core: `onboarding_get/set_state` (schema mở rộng, ghi nguyên tử) + `samples_list/open` + manifest ảnh mẫu
- **Refs:** REQ-U07-13, REQ-U07-15, REQ-U07-23, REQ-U07-24, AC-U07-01, AC-U07-17, `contracts/ipc-onboarding.md`
- **Depends:** T-F04-03
- **Files:** `crates/literaw-app/src/commands/onboarding.rs`, `crates/literaw-app/tests/onboarding.rs`, `resources/samples/manifest.json`, `resources/samples/LICENSE`
- **Mô tả:** Chờ Q-U07-04; tmp+rename; trường cũ `completedSteps` giữ; `samples_open` sao chép idempotent (SHA-256); không log đường dẫn người dùng. Ảnh thật thêm khi Q-U07-05 xong (trước đó dùng fixture nhỏ).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-ONB-001 (phần state + samples), TC-UNIT-ONB-011
- **DoD:**
  - [ ] DoD chung; `cargo run -p gen-contracts` diff sạch
- **Trạng thái:** Todo

## T-U07-02 — Core: `app_gpu_selftest` (shader 1 MP × 3 pass, tier, WARP, hủy)
- **Refs:** REQ-U07-09, REQ-U07-10, AC-U07-07, AC-U07-08
- **Depends:** T-U07-01, T-P11-15
- **Files:** `crates/literaw-gpu/src/selftest.rs`, `crates/literaw-gpu/tests/selftest.rs`, `crates/literaw-app/src/commands/onboarding.rs`
- **Mô tả:** Ngưỡng tier lấy từ P11; chạy luồng nền; `CancellationToken`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-ONB-001
- **DoD:**
  - [ ] DoD chung; ≤ 2 s trên máy Tier B (ghi số đo vào verification)
- **Trạng thái:** Todo

## T-U07-03 — UI thuần: `classifyGpu`, hợp nhất `genre-mapping`, `SKILL_TO_LEVEL`, state store
- **Refs:** REQ-U07-08, REQ-U07-09, REQ-U07-11, REQ-U07-12, AC-U07-06, AC-U07-07, AC-U07-09
- **Depends:** T-U07-01
- **Files:** `ui/src/lib/onboarding/{gpu/classify.ts,genre/mapping.ts,state.svelte.ts}`, `ui/tests/onboarding/{classify,mapping,state}.test.ts`
- **Mô tả:** Hàm thuần theo `onboarding_types.ts`; mapping hợp nhất (thứ tự, bỏ trùng, ≤ 6, max retouch, min level).
- **Routing:** model=haiku · effort=medium · agent=test-writer (test) → model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-ONB-004, TC-UNIT-ONB-005, TC-UNIT-ONB-007
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U07-04 — `bootOnboarding` + `SetupWizard` 4 bước + bỏ qua + banner mở-kèm-tệp + chunk lười
- **Refs:** REQ-U07-01, REQ-U07-02, REQ-U07-03, REQ-U07-05, REQ-U07-06, REQ-U07-07, REQ-U07-13, REQ-U07-21, REQ-U07-22, REQ-U07-25, AC-U07-01, AC-U07-02, AC-U07-04, AC-U07-05, AC-U07-15
- **Depends:** T-U07-02, T-U07-03, T-U01-08, T-F05-06
- **Files:** `ui/src/lib/onboarding/{index.ts,wizard/**}`, `ui/tests/onboarding/{boot,wizard}.test.ts`, `locales/vi.json`, `locales/en.json` (`common.onboarding.*` mới)
- **Mô tả:** Self-test khởi chạy song song khi wizard mở; Enter = Tiếp; `Esc` → xác nhận bỏ qua; dialog modal qua host U01; radio/checkbox group; registry bước cho phép chèn.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-ONB-001, TC-UNIT-ONB-002, TC-UNIT-ONB-003, TC-UNIT-ONB-006, TC-UNIT-ONB-010
- **DoD:**
  - [ ] DoD chung; bundle chính không chứa mã wizard (kiểm rollup stats)
- **Trạng thái:** Todo

## T-U07-05 — `Launcher` "Xem lại hướng dẫn nhanh" (thiết lập lại, tour, bật lại gợi ý)
- **Refs:** REQ-U07-14, AC-U07-10
- **Depends:** T-U07-04, T-U01-06
- **Files:** `ui/src/lib/onboarding/Launcher.svelte`, `ui/tests/onboarding/launcher.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Gắn vào mục menu `common.menu.help.tour` của U01.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-E2E-ONB-004 (bản component)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U07-06 — `tourEngine` thuần + `GuidedTour` + `Spotlight` (6 bước, tự bỏ bước thiếu, bỏ qua/thoát, đặt vị trí)
- **Refs:** REQ-U07-15, REQ-U07-16, REQ-U07-17, REQ-U07-18, AC-U07-11, AC-U07-12, AC-U07-13
- **Depends:** T-U07-05
- **Files:** `ui/src/lib/onboarding/tour/**`, `ui/tests/onboarding/tourEngine.test.ts`, `locales/vi.json`, `locales/en.json` (`common.tour.*`)
- **Mô tả:** Tour.json từ `contracts/tour.json`; test kiểm mọi `helpKey` trong tour tồn tại trong locales; sự kiện thiếu → nút "Tiếp" thủ công.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-ONB-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U07-07 — Coach mark CM-01…07: scheduler thuần + component + trigger
- **Refs:** REQ-U07-19, REQ-U07-20, AC-U07-14
- **Depends:** T-U07-04
- **Files:** `ui/src/lib/onboarding/coach/**`, `ui/tests/onboarding/coach.test.ts`, `locales/vi.json`, `locales/en.json` (`common.coach.*`)
- **Mô tả:** Đồng hồ tiêm; ≤ 1/120 s; hàng chờ 1; không khi kéo/tour/dialog.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-ONB-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U07-08 — Gắn trigger coach mark vào module (Edit, Retouch, Mask, Export) qua bus sự kiện
- **Refs:** REQ-U07-19
- **Depends:** T-U07-07
- **Files:** `ui/src/lib/onboarding/coach/coachmarks.ts`, `ui/tests/onboarding/coachTriggers.test.ts`
- **Mô tả:** Chỉ lắng nghe sự kiện có sẵn; sự kiện chưa có → ghi vào `ipc-onboarding.md` §3 và để CM đó ở trạng thái tắt.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-ONB-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U07-09 — Nội dung: chuỗi vi/en wizard/tour/coach, tool-leaf 4 trường, anchor guide, ảnh mẫu thật
- **Refs:** REQ-U07-22, REQ-U07-24, AC-U07-15, AC-U07-17
- **Depends:** T-U07-04
- **Files:** `locales/vi.json`, `locales/en.json`, `resources/samples/**`
- **Mô tả:** UX Lead viết vi; i18n-translator en; ảnh sau khi Legal duyệt Q-U07-05.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator + model=human · effort=medium · agent=reviewer
- **Test trước:** TC-UNIT-ONB-010, TC-UNIT-ONB-011
- **DoD:**
  - [ ] `i18n:check` xanh; CI license ảnh mẫu xanh
- **Trạng thái:** Todo

## T-U07-10 — E2E + perf + usability: lần đầu, mở kèm tệp, ngôn ngữ, launcher, tour, bố cục, NVDA, offline
- **Refs:** AC-U07-01…17
- **Depends:** T-U07-06, T-U07-08, T-U07-09
- **Files:** `e2e/onboarding/*.spec.ts`, `tools/bench/onboarding/**`, `docs/08-qa/usability/U07-protocol.md`
- **Mô tả:** Playwright + tauri-driver Windows; usability n ≥ 5 theo protocol (bấm giờ wizard/tour).
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-020, TC-E2E-ONB-001…008, TC-PERF-ONB-001, TC-PERF-ONB-002, TC-E2E-012, TC-E2E-014, TC-E2E-016, TC-E2E-021
- **DoD:**
  - [ ] DoD chung; số đo vào verification
- **Trạng thái:** Todo

## T-U07-11 — Review + verification + RTM + CHG đề xuất (API onboarding, sự kiện tour, TC-E2E-020)
- **Refs:** Q-U07-01…08
- **Depends:** T-U07-10
- **Files:** `specs/features/SPEC-U07-onboarding/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review UX + Tech Lead review core.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
- **Trạng thái:** Todo
