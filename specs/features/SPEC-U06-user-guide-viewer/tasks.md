---
id: TASKS-U06
spec: SPEC-U06
status: Draft
---
# Tasks — SPEC-U06

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`); ESLint, `svelte-check` sạch; key i18n vi + en cùng PR; `pnpm i18n:check` + `pnpm guide:lint` xanh; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → {02, 03}`; `03 → 04`; `{02, 04} → 05 → {06, 07, 08, 09}`; `{08, 09} → 10`; `{05} → 11`; `{06, 07, 10, 11} → 12 → 13`.
IMP liên quan: IMP-GUIDE-001…007.

## T-U06-01 — Render markdown-it an toàn + anchor + link + ảnh + allowlist hậu kiểm
- **Refs:** REQ-U06-01, REQ-U06-02, REQ-U06-03, REQ-U06-18, AC-U06-01
- **Depends:** T-F00-03
- **Files:** `tools/guide-build/src/{build.ts,render/*.ts}`, `tools/guide-build/tests/render.test.ts`, `tools/guide-build/tests/fixtures/**`, `package.json`
- **Mô tả:** Theo `contracts/guide-build.md` §3; đầu ra xác định; chạy trên bộ guide thật, ghi danh sách lỗi hiện có làm baseline cho T-U06-11.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-001
- **DoD:**
  - [ ] DoD chung; build 2 lần cùng byte
- **Trạng thái:** Todo

## T-U06-02 — `pnpm guide:lint`: FM, ANCHOR, LINK, IMG, RAW-HTML, EXTERNAL, SIZE, PARITY, COUNT + báo cáo
- **Refs:** REQ-U06-03, REQ-U06-19, REQ-U06-20, REQ-U06-21, AC-U06-02, AC-U06-12
- **Depends:** T-U06-01
- **Files:** `tools/guide-build/src/lint/*.ts`, `tools/guide-build/src/report.ts`, `tools/guide-build/tests/lint.test.ts`
- **Mô tả:** Theo `contracts/guide-lint-rules.md`; `--json` cho CI annotation; `--sprint` đổi mức.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-002, TC-UNIT-GUIDE-008
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-03 — Chỉ mục MiniSearch lúc build + golden truy vấn vi/en
- **Refs:** REQ-U06-07, AC-U06-05
- **Depends:** T-U06-01, T-U01-11
- **Files:** `tools/guide-build/src/index.ts`, `tools/guide-build/tests/{search.test.ts,queries.vi.json,queries.en.json}`
- **Mô tả:** Dùng `fold()` của U01 (import, không chép); cấu hình §4; ≥ 30 truy vấn vi, ≥ 10 en.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-005, TC-UNIT-GUIDE-004
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-04 — Worker tìm kiếm + ánh xạ tô sáng + `searchGuide()`
- **Refs:** REQ-U06-07, REQ-U06-08, AC-U06-05, AC-U06-06
- **Depends:** T-U06-03
- **Files:** `ui/src/lib/guide/guideSearch.worker.ts`, `ui/src/lib/guide/search.ts`, `ui/tests/guide/search.test.ts`
- **Mô tả:** `loadJSON` lười; cụm trong ngoặc kép; fast-check ánh xạ vị trí; kiểm CSP `worker-src`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-004, TC-PERF-GUIDE-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-05 — `GuideDrawer` + `GuidePage` + `guideNav` (mở anchor, lịch sử, fallback vi, nhãn "Chưa dịch", độ rộng, đóng/focus)
- **Refs:** REQ-U06-04, REQ-U06-05, REQ-U06-06, REQ-U06-11, REQ-U06-12, REQ-U06-24, AC-U06-03, AC-U06-04, AC-U06-08, AC-U06-14
- **Depends:** T-U06-02, T-U06-04, T-U01-07, T-F05-12
- **Files:** `ui/src/lib/guide/{GuideDrawer.svelte,GuidePage.svelte,guideNav.svelte.ts,guideAssets.ts,moduleAnchors.ts}`, `ui/tests/guide/{nav.test.ts,fallback.test.ts}`, `locales/vi.json`, `locales/en.json` (`common.guide.*` mới)
- **Mô tả:** Lắng nghe `help:open-guide`; đăng ký `F1`, `Alt+←/→`, `Esc` qua ShortcutRegistry phạm vi `guide`; `lang` theo nội dung.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-003, TC-UNIT-GUIDE-005, TC-UNIT-GUIDE-010
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-06 — `GuideSearch.svelte` combobox (bàn phím, aria-live, kết quả + trích)
- **Refs:** REQ-U06-08, REQ-U06-09, AC-U06-06
- **Depends:** T-U06-05
- **Files:** `ui/src/lib/guide/GuideSearch.svelte`, `ui/tests/guide/searchUi.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Debounce 80 ms; `<mark>`; `result_count` ICU plural.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-GUIDE-003 (bản component)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-07 — Đổi locale giữ vị trí đọc + chạy lại tìm kiếm
- **Refs:** REQ-U06-10, AC-U06-07
- **Depends:** T-U06-05
- **Files:** `ui/src/lib/guide/guideNav.svelte.ts`, `ui/tests/guide/localeSwitch.test.ts`
- **Mô tả:** `offsetRatio` theo mục; giữ lịch sử.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-E2E-GUIDE-004 (bản component)
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-08 — "Dùng thử" `[[try:…]]` + render & lint `GUIDE-TRY`
- **Refs:** REQ-U06-13, REQ-U06-14, AC-U06-09
- **Depends:** T-U06-05, T-U05-02
- **Files:** `tools/guide-build/src/render/try.ts`, `tools/guide-build/src/lint/try.ts`, `ui/src/lib/guide/tryResolver.ts`, `ui/tests/guide/try.test.ts`, `locales/vi.json`, `locales/en.json`, `specs/changes/CHG-*-u06-reveal-temporarily.md` (nếu cần)
- **Mô tả:** Cần `PanelRegistry.revealTemporarily` — nếu U01 Approved và chưa có, mở CHG và dừng phần tạm hiện.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-09 — Công thức: schema, lint `GUIDE-RECIPE`, thẻ + "Áp dụng" + Hoàn tác
- **Refs:** REQ-U06-15, REQ-U06-16, REQ-U06-17, AC-U06-10
- **Depends:** T-U06-05, T-P02-06, T-U03-01
- **Files:** `tools/guide-build/src/{render/recipe.ts,lint/recipe.ts}`, `ui/src/lib/guide/recipe.ts`, `docs/05-ux/user-guide/recipes/*.json` (2 mẫu), `ui/tests/guide/recipe.test.ts`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Định dạng thông số bằng formatter U03; 1 lời gọi `dev_set_params` có `label`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-007
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-10 — `[[shortcuts:scope]]` sống từ ShortcutRegistry + lint scope
- **Refs:** REQ-U06-23, AC-U06-13
- **Depends:** T-U06-08, T-U06-09, T-U01-04
- **Files:** `tools/guide-build/src/{render/shortcuts.ts,lint/shortcuts.ts}`, `ui/src/lib/guide/GuidePage.svelte`, `ui/tests/guide/shortcuts.test.ts`
- **Mô tả:** Bảng `<th scope>`; chord theo bố cục bàn phím.
- **Routing:** model=haiku · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-009
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-11 — Nội dung: sửa baseline lỗi lint, anchor tường minh H3, đổi tên tệp en, đạt ≥ 40 bài, bài `00#goi-y-va-tro-giup`
- **Refs:** REQ-U06-03, REQ-U06-20, REQ-U06-21, AC-U06-12
- **Depends:** T-U06-02
- **Files:** `docs/05-ux/user-guide/vi/*.md`, `docs/05-ux/user-guide/en/*.md`, `docs/05-ux/user-guide/media/**`
- **Mô tả:** Chỉ sau Q-U06-01/-02; en do i18n-translator, người duyệt UX Lead.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator + model=human · effort=medium · agent=reviewer
- **Test trước:** TC-UNIT-GUIDE-008
- **DoD:**
  - [ ] `guide:lint --sprint S8` xanh
- **Trạng thái:** Todo

## T-U06-12 — E2E: mọi `guide_anchor`, fallback, tìm, locale, try, recipe, a11y, offline, perf
- **Refs:** AC-U06-01, AC-U06-03, AC-U06-04, AC-U06-06, AC-U06-07, AC-U06-08, AC-U06-09, AC-U06-10, AC-U06-11
- **Depends:** T-U06-06, T-U06-07, T-U06-10, T-U06-11
- **Files:** `e2e/guide/*.spec.ts`, `tools/bench/guide/**`
- **Mô tả:** Lặp toàn bộ tool-leaf; NVDA; mạng chặn; Tier C bench.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-004, TC-E2E-016, TC-E2E-021, TC-E2E-GUIDE-001…008, TC-PERF-GUIDE-001, TC-PERF-GUIDE-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Todo

## T-U06-13 — Review + verification + RTM + CHG đề xuất (API guide_*, U01)
- **Refs:** Q-U06-01…07
- **Depends:** T-U06-12
- **Files:** `specs/features/SPEC-U06-user-guide-viewer/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review; tổng hợp CHG.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
- **Trạng thái:** Todo
