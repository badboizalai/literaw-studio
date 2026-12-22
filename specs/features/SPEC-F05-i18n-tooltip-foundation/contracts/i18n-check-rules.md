# Danh mục rule `tools/i18n-check` & ESLint — SPEC-F05

Chạy: `pnpm i18n:check` (mặc định: mọi rule mức error/warn như bảng); `--report` (thêm orphan/glossary chi tiết); `--json` (CI annotation `file:line rule message`); `--scan-source` (REQ-F05-10).
Mức **E** = fail CI; **W** = cảnh báo (không fail) — chuyển E tại string freeze nếu ghi "→E@freeze".

| Mã rule | Mức | Kiểm tra | Nguồn | TC |
|---|---|---|---|---|
| I18N-SCHEMA | E | Tệp hợp lệ theo `locale.schema.json` (module, regex đoạn, tool-leaf đủ 4 trường) | REQ-F05-04 | TC-UNIT-I18N-011 |
| I18N-PARITY | E (locale `release:true`) / W (khác) | Tập key bằng nhau giữa vi và mọi locale phát hành | REQ-F05-03, I18N-T02 | TC-UNIT-I18N-001 |
| I18N-EMPTY | E | Giá trị rỗng, `@todo`, `???`, `TODO`, chỉ khoảng trắng | Constitution 5.1 | TC-UNIT-I18N-002 |
| I18N-NFC | E | `s.normalize("NFC") === s` (`--fix-nfc` tự sửa) | REQ-F05-20 | TC-UNIT-I18N-009 |
| I18N-LEN | E | `label` ≤ 28, `tooltip_short` ≤ 80, `tooltip_long` ≤ 600 (đếm grapheme bằng `Intl.Segmenter`) | REQ-F05-05 | TC-UNIT-I18N-012 |
| I18N-PLACEHOLDER | E | Parse ICU-lite thành công; tập tên biến bằng nhau giữa locale; không `{x:3}` thô (phải escape `'{x:3}'`) | REQ-F05-06, I18N-T03 | TC-UNIT-I18N-003 |
| I18N-ANCHOR | E (vi) / W (en, Q-F05-06) | `guide_anchor` trỏ heading tồn tại trong `docs/05-ux/user-guide/vi/<file>.md` (ưu tiên `{#anchor}`, sau đó slug bỏ dấu) | REQ-F05-05 | TC-UNIT-I18N-013 |
| I18N-ERRKEY | E | Mọi `messageKey` trong `error-codes.json` (SPEC-F04) tồn tại | REQ-F04-05 | TC-UNIT-IPC-004 |
| I18N-ORPHAN | W | Key không được tham chiếu trong `ui/src/**` hoặc registry tool | REQ-F05-24 | TC-UNIT-I18N-008 |
| I18N-GLOSSARY | W →E@freeze | Thuật ngữ cấm/bắt buộc theo `locales/_glossary_rules.json` (sinh từ `02-ba/05_GLOSSARY.md`) | FR-163, I18N-T06 | TC-UNIT-I18N-016 |
| I18N-META | E | `_meta.json` hợp lệ `locale-meta.schema.json`; mỗi locale có tệp tương ứng | REQ-F05-21 | TC-UNIT-I18N-010 |
| SRC-DIACRITIC | E | `[À-ỹ]` trong `.rs/.ts/.svelte` ngoài `locales/`, `docs/`, `**/fixtures/**`, `**/*.test.*` | REQ-F05-10 | TC-UNIT-I18N-014 |

## ESLint (`tools/eslint-plugin-literaw`)
| Rule | Mức | Hành vi | TC |
|---|---|---|---|
| `literaw/no-literal-ui-string` | error | Text node Svelte có chữ cái (`\p{L}`); thuộc tính `title`, `placeholder`, `aria-label`, `alt`, `label` là literal; đối số literal của `toast()`, `confirm()`, `dialog.*`. Allowlist: `EV, px, MP, ms, K, %, ×, →, ·, —`, chuỗi khớp regex key | TC-UNIT-I18N-014 |
| `literaw/require-help-key` | error | `button`, `input`, `select`, `textarea`, phần tử `role ∈ {slider, menuitem, tab, switch, checkbox}` và component `Slider, IconButton, Toggle, Select, Segmented` phải có `data-help-key`, `use:help`, hoặc là con trực tiếp của `<HelpTip>` | TC-UNIT-I18N-015 |
`literaw/require-help-key` nhận tùy chọn `{ emitHelpKeys?: string }` (CHG-0036, SPEC-U05): nối mọi key literal vào tệp đó, mỗi dòng một key, không đổi việc báo lỗi; không truyền thì không ghi tệp.
Miễn trừ: `// eslint-disable-next-line literaw/<rule> -- <lý do>`; thiếu lý do → lỗi (`eslint-comments/require-description`).

## Ví dụ lỗi dữ liệu đã phát hiện khi viết spec (phải sửa ở T-F05-05)
| Key | vi | en | Rule |
|---|---|---|---|
| `batch.rename.pattern.tooltip_long` | `…{ten}_{so:3}…` | `…{name}_{seq:3}…` | I18N-PLACEHOLDER (biến lệch, cú pháp ICU sai) |
| `export.file.naming.tooltip_long` | (kiểm) | `…{name}_{seq:3}…` | I18N-PLACEHOLDER |
| `common.settings.tooltips`, `common.settings.tooltip_delay` | chuỗi đơn cho control | — | Hiến chương 6.1 (control thiếu tooltip) |
| `common.error.{generic,raw_decode,…}` | 9 key tên khác `ErrorCode` | — | I18N-ERRKEY (đổi tên theo `error-codes.json` SPEC-F04) |
