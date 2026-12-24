---
id: TASKS-U05
spec: SPEC-U05
status: Active
---
# Tasks — SPEC-U05

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test viết trước và xanh (`pnpm test`); ESLint (`no-literal-ui-string`, `require-help-key`), `svelte-check` sạch; key i18n vi + en cùng PR; `pnpm i18n:check` xanh; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved (cần → CHG).

Đồ thị (khớp `Depends`): `01 → {02, 03, 07}`; `02 → 04 → 05`; `03 → 08`; `{04, 08} → 06`; `{03, 07} → 09 → 10`; `{06, 08, 10} → 11`; `{05, 07, 11} → 12 → 13`.
IMP liên quan: IMP-TIP-001…006.

## T-U05-01 — `parseLong` thuần + fixture vi/en
- **Refs:** REQ-U05-04, AC-U05-05
- **Depends:** T-F05-06
- **Files:** `ui/src/lib/help/parseLong.ts`, `ui/tests/help/parseLong.test.ts`
- **Mô tả:** Theo `contracts/help-lint-rules.md` §2; dùng chung cho UI và lint (export ESM thuần, không import Svelte).
- **Routing:** model=haiku · effort=medium · agent=test-writer (test) → model=sonnet · effort=low · agent=implementer-ui (code)
- **Test trước:** TC-UNIT-HELP-005
- **DoD:**
  - [ ] DoD chung; bảng fixture (chuỗi rỗng, không nhãn, nhãn sai thứ tự, chỉ một nhãn, hoa/thường, NFD) → `unstructured`/phần đúng, không ném lỗi (không thêm dependency fast-check)
- **Trạng thái:** Done (PR #217)

## T-U05-02 — Mở rộng F05: ESLint `emitHelpKeys` + dump registry → `build/help-keys.json`
- **Refs:** REQ-U05-14, AC-U05-01
- **Depends:** T-U05-01, T-F05-10, T-U01-03, T-U01-04
- **Files:** `tools/eslint-plugin-literaw/src/rules/require-help-key.ts`, `tools/eslint-plugin-literaw/tests/require-help-key.test.ts`, `pnpm-workspace.yaml`, `specs/features/SPEC-F05-i18n-tooltip-foundation/contracts/i18n-check-rules.md`, `ui/src/lib/help/HelpContent.svelte`, `tools/help-keys/**`, `package.json` (script `build:registries`), `specs/changes/CHG-nnnn-u05-f05-help-extensions.md`
- **Mô tả:** F05 đã Approved → trước tiên tạo CHG cộng thêm (tùy chọn `emitHelpKeys` của `require-help-key`, slot thân `HelpTip` cho `HelpTipBody`) và chờ duyệt rồi mới sửa mã F05. Tùy chọn rule ghi key literal; script Node nạp module đăng ký panel/shortcut (`PanelDescriptor.toolKey`, `ShortcutAction.toolKey`) với mock catalog fixture; dump `build/shortcuts.json` (`actionId, keys, toolKey`) cho `HELP-SHORTCUT`; hợp nhất + sắp xếp ổn định.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-001 (fixture Svelte → tập key mong đợi)
- **DoD:**
  - [ ] DoD chung; output xác định (chạy 2 lần cùng byte)
- **Trạng thái:** Done (PR #268)

## T-U05-03 — Rule `HELP-*` văn bản: UI-KEY, LONG-STRUCT, ANCHOR-EN/FORMAT, NO-URL, SHORTCUT
- **Refs:** REQ-U05-01, REQ-U05-04, REQ-U05-10, REQ-U05-13, REQ-U05-15, REQ-U05-21, AC-U05-03, AC-U05-09, AC-U05-14
- **Depends:** T-U05-01, T-F05-03
- **Files:** `tools/i18n-check/src/rules/help/{uiKey,longStruct,anchorEn,anchorFormat,noUrl,shortcut}.ts`, `tools/i18n-check/tests/help/**`
- **Mô tả:** Theo bảng rule; dùng parser có vị trí của F05 để annotation trỏ đúng dòng; mức W/E theo cờ `--sprint`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-004, TC-UNIT-HELP-009, TC-UNIT-HELP-012
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #236)

## T-U05-04 — `content.ts` + `HelpTipBody.svelte` (tầng 1, tầng 2 bốn khối, phím từ registry, mặc định slider, lý do khóa)
- **Refs:** REQ-U05-03, REQ-U05-04, REQ-U05-16, REQ-U05-20, AC-U05-03, AC-U05-04, AC-U05-05, AC-U05-11
- **Depends:** T-U05-02, T-F05-12
- **Files:** `ui/src/lib/help/{content.ts,HelpTipBody.svelte}`, `ui/tests/help/helpTipBody.test.ts`, `locales/vi.json`, `locales/en.json` (`common.tooltip.{what,when,default_value}`; lý do khóa dùng `common.tooltip.disabled_reason` sẵn có)
- **Mô tả:** Memo theo `(key, locale)`; `<h4>` cho nhãn phần; giá trị mặc định định dạng `Intl` qua `HelpTarget.slider.format`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-003, TC-UNIT-HELP-005
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #250; nối vào `HelpContent.svelte` ở PR #268)

## T-U05-05 — Tầng 3: nút "Xem hướng dẫn", F1 lần hai, fallback anchor
- **Refs:** REQ-U05-09, REQ-U05-17, AC-U05-08, AC-U05-12
- **Depends:** T-U05-04
- **Files:** `ui/src/lib/help/HelpTipBody.svelte`, `ui/src/lib/help/controller.ts`, `ui/src/lib/help/controller.test.ts`, `ui/tests/help/tier3.test.ts`
- **Mô tả:** Emit `help:open-guide{anchor, sourceKey}` đúng 1 lần, đóng tooltip, trả focus. F1 theo DEC-101 (CHG-0030): `keyDown("F1")` khi `phase === "l2"` → `openGuide()`; F1 ở trạng thái khác giữ hành vi F05 (test hồi quy `controller.test.ts` hiện có phải xanh). Không `Shift+F1`, không cờ cấu hình.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-008, TC-UNIT-HELP-011
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #271)

## T-U05-06 — `HelpMedia.svelte` + `help-media.json` loader (giữ chỗ, decode, loop, reduced motion, alt, lỗi)
- **Refs:** REQ-U05-05, REQ-U05-06, REQ-U05-08, REQ-U05-18, AC-U05-06, AC-U05-12
- **Depends:** T-U05-04, T-U05-08
- **Files:** `ui/src/lib/help/HelpMedia.svelte`, `ui/tests/help/helpMedia.test.ts`, `locales/vi.json`, `locales/en.json` (`common.tooltip.{example_alt,example_play,example_pause}`)
- **Mô tả:** Kiểm thực tế loop WebP trên WebView2; fallback JS nếu cần (plan §6).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-006
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #295)

## T-U05-07 — `HelpRegistry` + dev overlay `Ctrl+Alt+H` + `window.__literawHelp` (dev/test)
- **Refs:** REQ-U05-12, AC-U05-01
- **Depends:** T-U05-01, T-F05-12
- **Files:** `ui/src/lib/help/{registry.svelte.ts,DevHelpOverlay.svelte}`, `ui/tests/help/registry.test.ts`, `locales/vi.json`, `locales/en.json` (`common.tooltip.dev_missing_key`)
- **Mô tả:** Hook vào `use:help`; không rò bộ nhớ (WeakRef/cleanup); bị loại khỏi bản release bằng `import.meta.env`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-001
- **DoD:**
  - [ ] DoD chung; bundle release không chứa overlay (kiểm bằng grep build)
- **Trạng thái:** Done (PR #240)

## T-U05-08 — Công cụ media: `encode.sh`, `pnpm help:media`, rule HELP-MEDIA-*
- **Refs:** REQ-U05-07, REQ-U05-13, AC-U05-07
- **Depends:** T-U05-03
- **Files:** `tools/help-media/**`, `tools/i18n-check/src/rules/help/media*.ts`, `tools/i18n-check/tests/help/media/**`, `package.json`
- **Mô tả:** Đọc header WebP (RIFF/VP8X/ANIM/ANMF) không cần thư viện native; `tools/help-media/sources.json` + rule `HELP-MEDIA-SOURCE` (E: tệp thiếu mục hoặc license ∉ {`CC0-1.0`, `internal-model-release`}); schema `help-media.schema.json`; `cargo deny`/license libwebp (BSD) ghi vào THIRD_PARTY nếu đóng gói công cụ.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-007
- **DoD:**
  - [ ] DoD chung
- **Trạng thái:** Done (PR #277)

## T-U05-09 — `pnpm help:catalog` + HELP-CATALOG-SYNC + chuyển ghi chú sang `_notes`
- **Refs:** REQ-U05-02, AC-U05-02
- **Depends:** T-U05-03, T-U05-07
- **Files:** `tools/help-catalog/**`, `locales/_notes/vi.notes.json`, `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md` (sinh lại), `tools/i18n-check/src/rules/help/catalogSync.ts`
- **Mô tả:** Theo DEC-101 (locales là nguồn; Q-U05-06 đã đóng ở CHG-0030). Lần đầu: đối chiếu catalog cũ ↔ locales, liệt kê khác biệt cho Content quyết định trước khi ghi đè.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-HELP-002
- **DoD:**
  - [ ] DoD chung; báo cáo khác biệt lần đầu đính PR
- **Trạng thái:** Done (PR #279)

## T-U05-10 — Nội dung đợt 1: sửa anchor sai/gãy, nhãn phần `tooltip_long`, phủ key U01–U04
- **Refs:** REQ-U05-01, REQ-U05-04, REQ-U05-10, REQ-U05-11, REQ-U05-19, AC-U05-09, AC-U05-10
- **Depends:** T-U05-09
- **Files:** `locales/vi.json`, `locales/en.json`, `locales/_help_anchor_reviewed.json`, `tools/i18n-check/src/rules/help/anchorSemantic.ts`
- **Mô tả:** Theo danh sách spec §6; rule HELP-ANCHOR-SEMANTIC (W). Bản en do i18n-translator; UX Lead duyệt theo checklist `content-workflow.md` §4.
- **Routing:** model=haiku · effort=medium · agent=i18n-translator (nháp) + model=human · effort=medium · agent=reviewer (UX Lead duyệt)
- **Test trước:** TC-UNIT-HELP-010
- **DoD:**
  - [ ] `help-coverage.json` đạt ngưỡng S4
- **Trạng thái:** In Progress (PR #313) — phần làm được trong `Files:` đã xong; DoD S4 chưa đạt: 3 key UI còn là chuỗi thường (`common.button.close`, `common.button.learn_more`, `common.menu.edit.undo`, cần sửa `ui/src`) và anchor en hợp lệ 1/32 key UI (cần ≥ 30 %, sổ hướng dẫn en chỉ có bài 01, 03).

## T-U05-11 — Media đợt 1 (≥ 20 control Tier 1) + nội dung đợt 2 (module S5–S7)
- **Refs:** REQ-U05-07, REQ-U05-19, REQ-U05-22
- **Depends:** T-U05-06, T-U05-08, T-U05-10
- **Files:** `ui/public/assets/help/**`, `tools/help-media/sources.json`, `locales/vi.json`, `locales/en.json`
- **Mô tả:** Lặp theo module khi module Done; nguồn ảnh chỉ CC0-1.0 hoặc ảnh nội bộ có model release (giấy lưu ngoài repo), mỗi tệp một mục `sources.json`; PM (A), Content/Trend Curator (R), UX Lead duyệt.
- **Routing:** model=human · effort=high · agent=reviewer (UX/Content) + model=haiku · effort=low · agent=i18n-translator
- **Test trước:** TC-UNIT-HELP-007, TC-UNIT-HELP-013
- **DoD:**
  - [ ] Ngưỡng S7 đạt
- **Trạng thái:** In Progress (PR #325) — đã có 26 media (ảnh CC0, dựng bằng node CPU của engine); 222/222 tool-leaf đủ 4 trường vi/en. DoD S7 chưa đạt: 3 key UI còn là chuỗi thường và anchor en hợp lệ 1/32 key UI (cần ≥ 85 %, sổ en chỉ có bài 01, 03, 13); media 0/32 key UI vì slider Develop chưa đăng ký `use:help` (14/31 tham số `oneclick`/`basic` có media). Media chưa hiện trong app: `HelpMedia` chưa gắn vào `HelpTipBody`, build chưa chạy `pnpm help:media`. Chờ UX Lead duyệt ảnh.

## T-U05-12 — E2E phủ runtime + a11y + đổi locale + media perf; gắn CI báo cáo phủ
- **Refs:** AC-U05-01, AC-U05-04, AC-U05-06, AC-U05-11, AC-U05-12, AC-U05-13, AC-U05-15
- **Depends:** T-U05-05, T-U05-07, T-U05-11
- **Files:** `e2e/help/*.spec.ts`, `.github/workflows/pr.yml` (job `web`, sau bước `pnpm i18n:check`: artifact + ngưỡng), `tools/i18n-check/src/report.ts`
- **Mô tả:** Ma trận route × UiLevel; NVDA script (Windows runner); PerformanceObserver CLS; heap.
- **Routing:** model=haiku · effort=medium · agent=test-writer
- **Test trước:** TC-E2E-HELP-001…006, TC-PERF-HELP-001, TC-UNIT-HELP-013
- **DoD:**
  - [ ] DoD chung; job CI fail khi dưới ngưỡng
- **Trạng thái:** In Progress (PR #336) — có báo cáo phủ, TC-UNIT-HELP-013, E2E cho phần app đã render và bước CI. DoD chưa đạt: gate S4 còn `continue-on-error` (anchor en 3 %, 3 key là chuỗi thường); E2E-002/003 và fallback của 005 là `fixme` (chưa có control khóa, media, U06); NVDA chưa thử.

## T-U05-13 — String freeze S8: bật "→E@S8", review, verification, RTM
- **Refs:** REQ-U05-13, REQ-U05-22, DEC-101 (CHG-0030)
- **Depends:** T-U05-12
- **Files:** `tools/i18n-check/config.json`, `specs/features/SPEC-U05-tooltip-3-levels-catalog/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Opus review toàn bộ; chuyển mức rule; ký duyệt nội dung.
- **Routing:** model=opus · effort=high · agent=reviewer
- **Test trước:** n/a (review)
- **DoD:**
  - [ ] Ma trận AC đủ bằng chứng; 100 % phủ
- **Trạng thái:** In Progress (PR #TBD) — đã review, đo phủ và ghi RTM. Chưa bật "→E@S8": mức S8 cho 231 lỗi trên nội dung thật (4 trường 90 %, anchor en 12 %, media 0/60) và rule `HELP-*` chưa nối vào `pnpm i18n:check`. Việc còn lại: `verification.md` §6. Chờ T-U05-10/11/12 xong và UX Lead ký duyệt.
