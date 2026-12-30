---
id: TASKS-U06
spec: SPEC-U06
status: Active
---
# Tasks — SPEC-U06

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff (không tính nội dung bài). **DoD chung:** test viết trước và xanh (`pnpm test`); ESLint, `svelte-check` sạch; key i18n vi + en cùng PR, tool-leaf mới đủ 4 trường, `keys.gen.ts` và `04_TOOLTIP_CONTENT_CATALOG.md` sinh lại; `pnpm i18n:check` xanh; `pnpm guide:lint` xanh từ T-U06-11; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → {02, 03}`; `03 → 04`; `{02, 04} → 05 → {06, 07, 08, 09}`; `{08, 09} → 10`; `02 → 11 → 14`; `{10, 11} → 15`; `{06, 07, 10, 14, 15} → 12 → 13`. Ngoài spec còn chờ: {T-U01-07, T-U09-02} → 05; T-U01-09 → 12.
IMP liên quan: IMP-GUIDE-001…005 (006 thuộc U07, 007 hoãn sau v1).

## T-U06-01 — Render markdown-it an toàn + anchor + link + ảnh + allowlist hậu kiểm
- **Refs:** REQ-U06-01, REQ-U06-02, REQ-U06-03, REQ-U06-18, AC-U06-01
- **Depends:** T-F00-03
- **Files:** `tools/guide-build/{package.json,tsconfig.json}`, `tools/guide-build/src/{build.ts,cli.ts,vite.ts,frontmatter.ts}`, `tools/guide-build/src/render/*.ts`, `tools/guide-build/tests/render.test.ts`, `tools/guide-build/tests/fixtures/**`, `ui/vite.config.ts`, `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml`, `.gitignore`
- **Mô tả:** Theo `contracts/guide-build.md` §1–§3; đầu ra xác định ở `ui/public/guide/`; `guidePlugin()` chạy ở `buildStart`. Chạy trên bộ guide thật, ghi danh sách lỗi hiện có làm đầu vào cho T-U06-11.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-001
- **DoD:**
  - [x] DoD chung; build 2 lần cùng byte; `pnpm build` có `dist/guide/vi/toc.json`
  - [x] `pnpm licenses list`: `markdown-it` và phụ thuộc của nó có license cho phép
- **Trạng thái:** Done (PR #415)

## T-U06-02 — `pnpm guide:lint`: FM, ANCHOR, LINK, IMG, RAW-HTML, EXTERNAL, SIZE, PARITY, COUNT + báo cáo
- **Refs:** REQ-U06-03, REQ-U06-19, REQ-U06-20, REQ-U06-21, AC-U06-02, AC-U06-12
- **Depends:** T-U06-01
- **Files:** `tools/guide-build/src/lint/*.ts`, `tools/guide-build/src/{cli.ts,report.ts}`, `tools/guide-build/tests/lint.test.ts`, `package.json`
- **Mô tả:** Theo `contracts/guide-lint-rules.md`; `--json` cho CI annotation; `--sprint` đổi mức. Chưa thêm bước CI (nội dung hiện có còn lỗi E, T-U06-11 thêm).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-002, TC-UNIT-GUIDE-008
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #428)

## T-U06-03 — Chỉ mục MiniSearch lúc build + golden truy vấn vi/en
- **Refs:** REQ-U06-07, AC-U06-05
- **Depends:** T-U06-01, T-U01-11
- **Files:** `tools/guide-build/src/{index.ts,build.ts}`, `tools/guide-build/package.json`, `pnpm-lock.yaml`, `tools/guide-build/tests/{search.test.ts,queries.vi.json,queries.en.json}`
- **Mô tả:** Dùng `fold()` của U01 (import, không chép); cấu hình §4; ≥ 30 truy vấn vi, ≥ 10 en (chỉ trỏ bài en đã có).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-UI-005, TC-UNIT-GUIDE-004
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #430)

## T-U06-04 — Worker tìm kiếm + ánh xạ tô sáng + `searchGuide()`
- **Refs:** REQ-U06-07, REQ-U06-08, AC-U06-05, AC-U06-06
- **Depends:** T-U06-03
- **Files:** `ui/src/lib/guide/guideSearch.worker.ts`, `ui/src/lib/guide/search.ts`, `ui/tests/guide/search.test.ts`, `ui/bench/guide/search.bench.ts`, `ui/package.json`, `pnpm-lock.yaml`
- **Mô tả:** `loadJSON` lười; cụm trong ngoặc kép; ánh xạ vị trí fold ↔ gốc kiểm bằng bảng fixture (NFC, NFD, `đ`); worker chạy dưới CSP hiện tại, không nới CSP. `minisearch` cùng phiên bản ghim với `tools/guide-build`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-004, TC-PERF-GUIDE-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #439)

## T-U06-05 — `GuideDrawer` + `GuidePage` + `guideNav` (mở anchor, F1, lịch sử, fallback vi, nhãn "Chưa dịch", bố cục, đóng/focus)
- **Refs:** REQ-U06-04, REQ-U06-05, REQ-U06-06, REQ-U06-11, REQ-U06-12, REQ-U06-24, REQ-U06-25, AC-U06-03, AC-U06-04, AC-U06-08, AC-U06-14, AC-U06-15
- **Depends:** T-U06-02, T-U06-04, T-U01-05, T-U01-07, T-U09-02, T-F05-12, T-U05-05
- **Files:** `ui/src/lib/guide/{GuideDrawer.svelte,GuidePage.svelte,guideNav.svelte.ts,guideAssets.ts,moduleAnchors.ts}`, `ui/src/lib/shell/AppShell.svelte` (gắn ngăn vào vùng `right`), `tools/guide-build/src/lint/moduleAnchor.ts`, `ui/tests/guide/{nav.test.ts,fallback.test.ts,drawer.test.ts}`, `locales/vi.json`, `locales/en.json` (`common.guide.*` mới), `ui/src/lib/i18n/keys.gen.ts` (sinh), `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (sinh)
- **Mô tả:** Lắng nghe `help:open-guide`; F1 và bố cục theo plan §2.2; `Alt+←/→`, `Esc` xử lý trong ngăn; phím đơn không lan ra shell; `lang` theo nội dung; `settings.ui.guide_width` đọc có kẹp.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-003, TC-UNIT-GUIDE-005, TC-UNIT-GUIDE-010
- **DoD:**
  - [x] DoD chung; test của F05/U05 (`controller.test.ts`, `tier3.test.ts`) và U01 vẫn xanh, không sửa
- **Trạng thái:** Done (PR #459)

## T-U06-06 — `GuideSearch.svelte` combobox (bàn phím, aria-live, kết quả + trích)
- **Refs:** REQ-U06-08, REQ-U06-09, AC-U06-06
- **Depends:** T-U06-05
- **Files:** `ui/src/lib/guide/{GuideSearch.svelte,GuideDrawer.svelte}`, `ui/tests/guide/searchUi.test.ts`, `locales/vi.json`, `locales/en.json`, `ui/src/lib/i18n/keys.gen.ts` (sinh), `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (sinh)
- **Mô tả:** Debounce 80 ms; `<mark>`; `result_count` ICU plural; `/` và `Ctrl+F` đưa focus vào ô tìm.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-GUIDE-003 (bản component)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #482)

## T-U06-07 — Đổi locale giữ vị trí đọc + chạy lại tìm kiếm
- **Refs:** REQ-U06-10, AC-U06-07
- **Depends:** T-U06-05
- **Files:** `ui/src/lib/guide/guideNav.svelte.ts`, `ui/tests/guide/localeSwitch.test.ts`
- **Mô tả:** `offsetRatio` theo mục; giữ lịch sử.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-E2E-GUIDE-004 (bản component)
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #485)

## T-U06-08 — "Dùng thử" `[[try:…]]` + render & lint `GUIDE-TRY`
- **Refs:** REQ-U06-13, REQ-U06-14, AC-U06-09
- **Depends:** T-U06-05, T-U03-01, T-U03-12
- **Files:** `tools/guide-build/src/{render/try.ts,lint/try.ts}`, `ui/src/lib/guide/{tryResolver.ts,GuidePage.svelte}`, `ui/src/lib/develop/controls/{Slider,Toggle,ColorWheel}.svelte` (chỉ thêm `data-help-key={toolKey}`), `ui/tests/guide/try.test.ts`, `docs/05-ux/user-guide/vi/04-mau-sac-hsl-color-grading.md`, `locales/vi.json`, `locales/en.json`, `ui/src/lib/i18n/keys.gen.ts` (sinh), `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (sinh)
- **Mô tả:** Theo plan §2.4, chỉ dùng `PanelRegistry.visible` có sẵn. Thêm `[[try:edit.curve.point]]` vào mục `#duong-cong`. Không tạm hiện panel ẩn (hoãn sau v1).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #472)

## T-U06-09 — Công thức: schema, lint `GUIDE-RECIPE`, thẻ + "Áp dụng" + Hoàn tác
- **Refs:** REQ-U06-15, REQ-U06-16, REQ-U06-17, AC-U06-10
- **Depends:** T-U06-05, T-P02-06, T-P13-11, T-U03-01, T-U03-03, T-U01-08
- **Files:** `tools/guide-build/src/{build.ts,render/recipe.ts,lint/recipe.ts}`, `ui/src/lib/guide/{recipe.ts,GuidePage.svelte}`, `docs/05-ux/user-guide/recipes/*.json` (2 mẫu, gồm `portrait_soft_bright`), `docs/05-ux/user-guide/{vi,en}/03-chinh-sua-co-ban.md`, `ui/tests/guide/recipe.test.ts`, `locales/vi.json`, `locales/en.json`, `ui/src/lib/i18n/keys.gen.ts` (sinh), `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (sinh)
- **Mô tả:** Theo plan §2.5; 1 lời gọi `dev_set_params` có `label = nameKey`. Giá trị mẫu ghi "điểm xuất phát", Trend Curator duyệt.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-007
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #477)

## T-U06-10 — `[[shortcuts:scope]]` sống từ ShortcutRegistry + lint scope
- **Refs:** REQ-U06-23, AC-U06-13
- **Depends:** T-U06-08, T-U06-09, T-U01-04, T-U01-11
- **Files:** `tools/guide-build/src/{render/shortcuts.ts,lint/shortcuts.ts}`, `ui/src/lib/guide/GuidePage.svelte`, `ui/tests/guide/shortcuts.test.ts`, `docs/05-ux/user-guide/vi/11-phim-tat.md`
- **Mô tả:** Bảng `<th scope>`; phím hiển thị như `ShortcutSheet`. Trong bài 11, thay các dòng đã có trong registry bằng `[[shortcuts:…]]`, giữ phần chữ cho phím chưa đăng ký.
- **Routing:** model=haiku · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-GUIDE-009
- **DoD:**
  - [x] DoD chung
- **Trạng thái:** Done (PR #502)

## T-U06-11 — Nội dung: sửa lỗi lint hiện có, anchor tường minh, đổi tên tệp en, bật lint trong CI
- **Refs:** REQ-U06-03, REQ-U06-19, REQ-U06-20, REQ-U06-21, AC-U06-02, AC-U06-12
- **Depends:** T-U06-02
- **Files:** `docs/05-ux/user-guide/vi/*.md`, `docs/05-ux/user-guide/en/*.md`, `.github/workflows/pr.yml` (job `web`: bước `pnpm guide:lint --report`, artifact `guide-coverage`, thêm `tools/guide-build/**` vào bộ lọc `web`)
- **Mô tả:** Thêm `{#…}` cho 12 mục H2 và 2 mục H3 ở vi (và H2/H3 ở en) còn thiếu, giữ đúng slug mà `guide_anchor` đang trỏ (`#xem-giai-thich-tung-cong-cu`, `#cach-dung-so-huong-dan`). Đổi tên `en/01-quick-start.md`, `en/13-ai-and-privacy.md` theo tệp vi và đổi anchor en/01 sang slug vi.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator + model=human · effort=medium · agent=reviewer
- **Test trước:** TC-UNIT-GUIDE-002, TC-UNIT-GUIDE-008
- **DoD:**
  - [x] `pnpm guide:lint` 0 lỗi E, chạy chặn trong CI
- **Trạng thái:** Done (PR #445)

## T-U06-14 — Bản en đợt 1: tệp 00, 02, 04, 05, 06 và mục còn thiếu của 03
- **Refs:** REQ-U06-21, REQ-U05-10, AC-U06-12
- **Depends:** T-U06-11
- **Files:** `docs/05-ux/user-guide/en/{00-gioi-thieu,02-thu-vien-va-chon-anh,03-chinh-sua-co-ban,04-mau-sac-hsl-color-grading,05-mask-chinh-cuc-bo,06-retouch-da}.md`
- **Mô tả:** Dịch từ vi, cùng tên tệp và anchor; `locale_status: draft` tới khi UX Lead duyệt.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator + model=human · effort=medium · agent=reviewer
- **Test trước:** TC-UNIT-GUIDE-008 (parity cho các tệp này)
- **DoD:**
  - [x] `guide:lint` không còn cảnh báo `GUIDE-PARITY` ở 6 tệp
- **Trạng thái:** Done (PR #455)

## T-U06-15 — Bản en đợt 2: tệp 07, 08, 10, 11, 12
- **Refs:** REQ-U06-21, REQ-U05-10, AC-U06-12
- **Depends:** T-U06-10, T-U06-11
- **Files:** `docs/05-ux/user-guide/en/{07-tao-dang-khuon-mat-va-co-the,08-hieu-ung-anh-sang-film,10-xu-ly-hang-loat-va-xuat-anh,11-phim-tat,12-cau-hoi-thuong-gap}.md`
- **Mô tả:** Như T-U06-14; bài 11 dùng `[[shortcuts:…]]` như bản vi.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator + model=human · effort=medium · agent=reviewer
- **Test trước:** TC-UNIT-GUIDE-008 (parity cho các tệp này)
- **DoD:**
  - [x] `guide:lint --sprint S8` không còn lỗi `GUIDE-PARITY`
- **Trạng thái:** Done (PR #505)

## T-U06-12 — E2E: mọi `guide_anchor`, F1, fallback, tìm, locale, try, recipe, a11y, offline, perf
- **Refs:** AC-U06-01, AC-U06-03, AC-U06-04, AC-U06-06, AC-U06-07, AC-U06-08, AC-U06-09, AC-U06-10, AC-U06-11, AC-U06-15
- **Depends:** T-U06-06, T-U06-07, T-U06-10, T-U06-14, T-U06-15, T-U01-09
- **Files:** `e2e/help/guide*.spec.ts` (dùng `e2e/help/playwright.config.ts` có sẵn), `ui/bench/guide/*.bench.ts`
- **Mô tả:** Lặp mọi anchor; IPC giả lập trên `vite preview`; mạng chặn; hai kích thước cửa sổ 1920 và 1366×768. NVDA và đo trên máy Tier B/C là bước thủ công, ghi vào `verification.md`.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-004, TC-E2E-016, TC-E2E-021, TC-E2E-GUIDE-001…008, TC-PERF-GUIDE-001, TC-PERF-GUIDE-002
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #522)

## T-U06-13 — Review + verification + RTM
- **Refs:** AC-U06-12, NFR-056, CHG-0066
- **Depends:** T-U06-12
- **Files:** `specs/features/SPEC-U06-user-guide-viewer/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review; UX Lead xem bố cục ngăn ở 1366×768; `guide:lint --sprint S8` xanh.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng
- **Trạng thái:** Done (PR #564)
