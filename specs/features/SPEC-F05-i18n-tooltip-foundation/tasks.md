---
id: TASKS-F05
spec: SPEC-F05
status: Draft
---
# Tasks — SPEC-F05

1 task = 1 PR ≤ 1 ngày agent, ≤ ~400 dòng diff. **DoD chung:** test xanh (`pnpm test`, `cargo nextest` nếu Rust); ESLint/svelte-check/fmt/clippy sạch; i18n vi+en; tooltip key cho control mới; RTM + `verification.md` cập nhật; chỉ sửa file trong `Files`; không sửa spec Approved.

Đồ thị: `01 → 06 → {07, 08, 13, 14, 15}`; `02 → 03 → 04`; `02 → 05`; `02 → 17`; `09, 10` độc lập (sau F00); `11 → 12 → 13`; `{06, 12} → 16`; tất cả → 18.

## T-F05-01 — Spike Paraglide JS (timebox 1 ngày, không merge)
- **Refs:** Q-F05-03, REQ-F05-01, ADR-008
- **Depends:** SPEC-F00
- **Files:** `spike/f05-paraglide/**`
- **Mô tả:** Với 766 key thực tế: (1) nested JSON; (2) tra key động `lookup(key)`; (3) ICU plural `{count, plural, …}`; (4) `setLocale` không reload + reactive Svelte 5 rune; (5) kích thước bundle. Kết luận A (Paraglide) / B (i18next) + ghi chú ADR-008.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** n/a (spike) — báo cáo bảng 5 tiêu chí
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (nhánh `spike/f05-paraglide`, CHG-010)

## T-F05-02 — `i18n-check` lõi: parser có vị trí, flatten, schema, parity, empty, NFC, regex
- **Refs:** REQ-F05-03, -04, -08, -20; rule I18N-SCHEMA/PARITY/EMPTY/NFC/META; IMP-I18N-002
- **Depends:** SPEC-F00
- **Files:** `tools/i18n-check/**`, `package.json` (script `i18n:check`), `specs/features/SPEC-F05-i18n-tooltip-foundation/contracts/locale*.schema.json` (copy sang `tools/i18n-check/schema/`)
- **Mô tả:** CLI Node/TS; validate JSON Schema (dùng validator có sẵn trong devDeps nếu đã qua license gate, ngược lại tự kiểm cấu trúc theo schema); output text/`--json`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-001, -002, -009, -011, -010 (phần meta) — fixture tốt/xấu trong `tools/i18n-check/fixtures/`
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #9)

## T-F05-03 — `i18n-check`: placeholder ICU-lite, độ dài grapheme, guide anchor
- **Refs:** REQ-F05-05, -06; I18N-PLACEHOLDER/LEN/ANCHOR
- **Depends:** T-F05-02
- **Files:** `tools/i18n-check/src/rules/{placeholder,length,anchor}.ts`, fixtures
- **Mô tả:** Parser ICU-lite (tên biến, plural/select/number, escape `'`); `Intl.Segmenter`; index heading guide (`{#anchor}` ưu tiên, slug bỏ dấu dự phòng); en anchor mức warn.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-003, TC-UNIT-I18N-012, TC-UNIT-I18N-013
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #16) — placeholder ở mức warn trong config cho tới T-F05-05 (2 key × 2 locale đang lỗi); length/anchor mức theo contract.

## T-F05-04 — `i18n-check --report`: orphan + glossary
- **Refs:** REQ-F05-24, FR-163
- **Depends:** T-F05-02
- **Files:** `tools/i18n-check/src/rules/{orphan,glossary}.ts`, `locales/_glossary_rules.json`
- **Mô tả:** Quét `ui/src/**`; sinh `_glossary_rules.json` khởi đầu từ `docs/02-ba/05_GLOSSARY.md` (≥ 20 thuật ngữ cốt lõi: Phơi sáng, Vùng sáng, Vùng tối, Điểm trắng, Điểm đen, Độ rõ, Khử mù, Độ rực, Bão hòa…).
- **Routing:** model=haiku · effort=medium · agent=test-writer (Opus review thuật ngữ)
- **Test trước:** TC-UNIT-I18N-008, TC-UNIT-I18N-016
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #21)

## T-F05-05 — Sửa dữ liệu locale hiện có theo rule mới
- **Refs:** AC-F05-05, Hiến chương 6.1, `contracts/i18n-check-rules.md` (bảng lỗi đã phát hiện)
- **Depends:** T-F05-03, SPEC-F04 T-F04-02 (bảng ErrorCode)
- **Files:** `locales/vi.json`, `locales/en.json`
- **Mô tả:** Escape placeholder minh họa (`'{'name'}'_'{'seq:3'}'` cho 2 key lỗi cú pháp ICU đã xác nhận ở spike T-F05-01: `export.file.naming.tooltip_long` và `batch.rename.pattern.tooltip_long`, CHG-010); chuyển `common.settings.tooltips|tooltip_delay` thành tool-leaf (`tooltip_mode`, `tooltip_delay`, thêm `language_picker`); đổi tên `common.error.*` theo `error-codes.json`; thêm `common.tooltip.{disabled_reason,explain}`. Nội dung vi do BA duyệt.
- **Routing:** model=haiku · effort=low · agent=i18n-translator (Opus review văn phong TT §6)
- **Test trước:** `pnpm i18n:check` xanh (mọi rule E)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (T-F05-05)

## T-F05-06 — Facade i18n UI + adapter (theo kết quả spike)
- **Refs:** REQ-F05-01, -02, -03, -07, -21; IMP-I18N-001
- **Depends:** T-F05-01, SPEC-F04 T-F04-08 (client IPC, có thể mock)
- **Files:** `ui/src/lib/i18n/{index.ts,adapter.*.ts}`, `ui/src/lib/i18n/*.test.ts`
- **Mô tả:** Triển khai đường A đã chốt (Paraglide JS 3.5.1 + `@inlang/plugin-icu1` 1.3.12 + bước flatten build-time từ `locales/*.json` lồng; plugin cài npm ghim phiên bản, trỏ cục bộ, cấm CDN và cấm `plugin-i18next` — CHG-010). Rune `locale`, `t/tTool/has/setLocale` (`{reload:false}`), fallback + dedupe warn, `html[lang]`, persist `settings_set`, mặc định `vi`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-005, -006, -007, -010
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #196)

## T-F05-07 — Sinh kiểu `MessageKey`/`ToolKey`
- **Refs:** REQ-F05-11 (kiểu), §2.3 plan
- **Depends:** T-F05-02
- **Files:** `tools/gen-i18n-types/**`, `ui/src/lib/i18n/keys.gen.ts`, CI job diff
- **Mô tả:** Sinh kiểu `MessageKey`/`ToolKey`.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** snapshot output trên fixture; CI `git diff --exit-code`
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #15)

## T-F05-08 — Formatters `Intl` theo locale
- **Refs:** REQ-F05-19, FR-159, IMP-I18N-004
- **Depends:** T-F05-06
- **Files:** `ui/src/lib/i18n/format.ts`, `format.test.ts`
- **Mô tả:** Formatters `Intl` theo locale.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #211)

## T-F05-09 — ESLint `no-literal-ui-string`
- **Refs:** REQ-F05-09, I18N-T01, FR-160
- **Depends:** SPEC-F00 (ESLint config) — cần license gate ESLint/plugin (Q-F05-08)
- **Files:** `tools/eslint-plugin-literaw/src/rules/no-literal-ui-string.ts`, tests, `eslint.config.js`
- **Mô tả:** ESLint `no-literal-ui-string`.
- **Routing:** model=sonnet · effort=high · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-014 (RuleTester ≥ 15 case valid/invalid)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #26)

## T-F05-10 — ESLint `require-help-key` + quét dấu tiếng Việt trong mã nguồn
- **Refs:** REQ-F05-10, REQ-F05-11
- **Depends:** T-F05-09
- **Files:** `tools/eslint-plugin-literaw/src/rules/require-help-key.ts`, `tools/i18n-check/src/rules/source-diacritic.ts`, tests
- **Mô tả:** ESLint `require-help-key` + quét dấu tiếng Việt trong mã nguồn.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-015, TC-UNIT-I18N-014 (phần SRC-DIACRITIC)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #30)

## T-F05-11 — Help controller (state machine thuần)
- **Refs:** REQ-F05-12, -13, -15, -18; TT-01…05, TT-09, TT-10
- **Depends:** SPEC-F00
- **Files:** `ui/src/lib/help/controller.ts`, `controller.test.ts`
- **Mô tả:** Theo sơ đồ plan §2.6; clock inject; chế độ on/shift/off; suppression; warm-up; long-press 500 ms (touch).
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-TIP-003, TC-UNIT-TIP-008, TC-UNIT-TIP-009 (fake timers)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #10)

## T-F05-12 — `HelpTip.svelte` + `use:help` + định vị + a11y
- **Refs:** REQ-F05-13, -14, -16, -17; TT-03, TT-06, TT-07; IMP-TIP-002
- **Depends:** T-F05-11, T-F05-06, T-F05-07
- **Files:** `ui/src/lib/help/{HelpTip.svelte,help.action.ts,position.ts,HelpContent.svelte}`, tests
- **Mô tả:** Render tầng 1/2 (plain text + `**bold**` + `\n`, không `{@html}`), nút "Xem hướng dẫn" phát `help:open-guide`, floating-ui flip/shift/offset/arrow, `role="tooltip"`, `aria-describedby`, reduced motion, lý do disabled, default + "Nhấp đúp để đặt lại".
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-UNIT-TIP-004, -005, -006, -007
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #201)

## T-F05-13 — Ràng buộc cài đặt tooltip & ngôn ngữ
- **Refs:** REQ-F05-18, REQ-F05-01 (tooltip đang mở)
- **Depends:** T-F05-12, T-F05-06
- **Files:** `ui/src/lib/help/settings-binding.ts`, `ui/src/lib/i18n/settings-binding.ts`, tests
- **Mô tả:** Ràng buộc cài đặt tooltip & ngôn ngữ.
- **Routing:** model=sonnet · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-TIP-009, TC-UNIT-TIP-004
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #238)

## T-F05-14 — Rust `Catalog` cho chuỗi native + lắng nghe đổi locale
- **Refs:** REQ-F05-22
- **Depends:** T-F05-06, SPEC-F04 T-F04-05 (event `settings://changed`)
- **Files:** `crates/literaw-app/src/i18n.rs`, `crates/literaw-app/tests/i18n_native.rs`
- **Mô tả:** Rust `Catalog` cho chuỗi native + lắng nghe đổi locale.
- **Routing:** model=sonnet · effort=low · agent=implementer-rust
- **Test trước:** TC-INT-I18N-001
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #468)

## T-F05-15 — Pseudo-locale `vi-XA` + demo `zh-CN` (20 key)
- **Refs:** REQ-F05-21, REQ-F05-23, NFR-058, IMP-I18N-006
- **Depends:** T-F05-06
- **Files:** `ui/src/lib/i18n/pseudo.ts`, `locales/_meta.json`, `locales/zh-CN.json` (dev, `release:false`)
- **Mô tả:** Pseudo-locale `vi-XA` + demo `zh-CN` (20 key).
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** TC-UNIT-I18N-010
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #246)

## T-F05-16 — E2E đổi locale + timing + screenshot + tooltip thật
- **Refs:** AC-F05-01, -09, -12, -15, -16; I18N-T07, I18N-T08
- **Depends:** T-F05-12, T-F05-15, SPEC-U01 (màn Develop tối thiểu — trước đó dùng trang demo `ui/src/routes/dev/i18n-demo`)
- **Files:** `e2e/i18n/*.spec.ts`, `e2e/help/*.spec.ts`
- **Mô tả:** E2E đổi locale + timing + screenshot + tooltip thật.
- **Routing:** model=sonnet · effort=medium · agent=implementer-ui
- **Test trước:** TC-E2E-I18N-001, TC-E2E-I18N-002, TC-E2E-TIP-001, TC-E2E-TIP-002, TC-PERF-I18N-001
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #483)

## T-F05-17 — Gắn CI: `i18n:check`, lint, gen types
- **Refs:** REQ-F05-08, NFR-057
- **Depends:** T-F05-02, T-F05-07, T-F05-09
- **Files:** `.github/workflows/ci.yml`
- **Mô tả:** Gắn CI: `i18n:check`, lint, gen types.
- **Routing:** model=haiku · effort=low · agent=implementer-ui
- **Test trước:** PR mẫu cố tình sai → CI đỏ (ghi link trong verification)
- **DoD:** DoD chung (đầu tệp) + các test ở mục "Test trước" xanh.
- **Trạng thái:** Done (PR #38)

## T-F05-18 — Verification + RTM
- **Refs:** mọi AC-F05-*
- **Depends:** tất cả
- **Files:** `specs/features/SPEC-F05-i18n-tooltip-foundation/verification.md`, `docs/03-requirements/04_RTM.md`
- **Mô tả:** Verification + RTM.
- **Routing:** model=sonnet · effort=low
- **DoD:** DoD chung (đầu tệp).
- **Trạng thái:** Done (PR #501)
- **Chi phí agent (ghi sau):** tokens/thời gian
