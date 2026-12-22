---
id: CHG-0036
title: SPEC-F05 — cộng thêm tùy chọn emitHelpKeys cho require-help-key và điểm cắm thân HelpTip
spec: SPEC-F05
status: Approved
owner: Tech Lead
---
# CHG-0036 — Phần mở rộng F05 cho SPEC-U05

## 1. Vấn đề

SPEC-U05 (REQ-U05-14, plan §2; CHG-0030) cần hai điểm mở rộng mà F05 (Approved) chưa có:

- **Trích key tĩnh:** `literaw/require-help-key` đang có `schema: []`, chỉ báo lỗi, không xuất được tập key.
- **Thân tooltip:** nội dung tầng 1/2 viết cứng trong `ui/src/lib/help/HelpContent.svelte` (mount bởi `help.action.ts`); U05 chưa có chỗ cắm `HelpTipBody`.

## 2. Đề xuất (chỉ cộng thêm, không đổi hành vi mặc định)

1. **`require-help-key` nhận tùy chọn `{ emitHelpKeys?: string }`** (đường dẫn tệp xuất).
   - Ghi mọi key *literal*: `data-help-key="…"`, `use:help={"…"}`, `use:help={{ key: "…" }}`, `<HelpTip key="…">`.
   - Bỏ qua biểu thức động (lấy từ dump registry, T-U05-02). Danh sách tệp bị bỏ qua giữ nguyên.
   - ESLint không có hook kết thúc toàn cục: rule nối mỗi key một dòng vào tệp; script `tools/help-keys` xóa tệp trước khi chạy (không dùng `--cache`), rồi khử trùng và sắp xếp → cùng đầu vào cho cùng byte.
   - Không truyền tùy chọn: hành vi y như cũ, không ghi tệp.
2. **Điểm cắm thân tooltip:** `HelpContent.svelte` giữ khung (mũi tên, kích thước, animation) và render phần thân qua `HelpTipBody` của U05, cùng props `{options, level, disabled, onguide}`. State machine, thời gian, định vị, ARIA và API của `HelpTip`/`use:help` không đổi.

## 3. Ảnh hưởng khi duyệt

- `specs/features/SPEC-F05-i18n-tooltip-foundation/contracts/i18n-check-rules.md`: thêm một câu về tùy chọn `emitHelpKeys`. Không đổi REQ/AC của `spec.md`.
- T-U05-02: sửa `require-help-key.ts` và test của nó.
- T-U05-04: thêm `ui/src/lib/help/HelpContent.svelte` vào `Files` (hiện chưa có).

## 4. Câu hỏi mở cho người duyệt

- Trong `ui/src` chưa có module nào đăng ký panel hay shortcut (`createPanelRegistry`/`createShortcutRegistry` chưa được gọi), nên dump registry của T-U05-02 chưa có gì để nạp. Đề xuất: `build/shortcuts.json` lấy từ `shortcuts.default.json` (`DEFAULT_SHORTCUTS`); phần `PanelDescriptor.toolKey` để rỗng tới khi có panel đăng ký.
- `Files` của T-U05-02 thiếu `tools/eslint-plugin-literaw/tests/require-help-key.test.ts`, `pnpm-workspace.yaml` (nếu `tools/help-keys` là package) và contract ở §3; đề xuất bổ sung.

## 5. Quyết định (2026-12-23)

Duyệt §2, §3 và cả hai đề xuất ở §4. T-U05-02 mở lại (Todo), làm cả phần thân HelpTip nếu T-U05-04 chưa làm.
