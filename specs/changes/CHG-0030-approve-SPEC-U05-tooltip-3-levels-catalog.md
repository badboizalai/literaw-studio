---
id: CHG-0030
title: Duyệt SPEC-U05-tooltip-3-levels-catalog (đóng câu hỏi mở Q-U05-01..08, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U05-tooltip-3-levels-catalog
status: Approved
owner: Tech Lead
---
# CHG-0030 — Duyệt SPEC-U05-tooltip-3-levels-catalog (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0022`). Toàn bộ câu hỏi mở `Q-U05-01`…`Q-U05-08` trong `specs/features/SPEC-U05-tooltip-3-levels-catalog/spec.md` được đóng, đối chiếu với mã đã merge (`ui/src/lib/help/controller.ts`, `tools/i18n-check/`, `tools/eslint-plugin-literaw/`, `locales/*.json`, `.github/workflows/pr.yml`, `ui/vite.config.ts`), các DEC (`DEC-007`, `DEC-010`, `DEC-101`, `DEC-102`, `DEC-104`) và spec đã `Approved` (`SPEC-F05`). Sau đó `SPEC-U05` chuyển `Approved` (`spec.md` v0.2, `plan.md` v0.2, `tasks.md` `Active`). Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt đồng bộ sau).

## 1. Quyết định đóng câu hỏi mở (Q-U05-01…08)

| Câu hỏi | Quyết định | Căn cứ & tác động |
|---|---|---|
| **Q-U05-01** (giới hạn media) | **≤ 80 KB/tệp (81 920 byte), tổng ≤ 8 MiB.** | Đã chốt ở `DEC-101`; FR-168 (150 KB)/IMP-TIP-006 (40 KB) sửa ở đợt sync tài liệu. |
| **Q-U05-02** (4 trường cho mọi tool-leaf hay chỉ Tier 1–2) | **4 trường cho mọi tool-leaf** (`HELP-UI-KEY` E); cấu trúc 4 phần `HELP-LONG-STRUCT` W, lên E từ S8 chỉ cho tool-leaf `oneclick`/`basic`. | `DEC-007`, `DEC-101` ("đủ 4 trường cho mọi control lá"); theo đề xuất spec. |
| **Q-U05-03** (BR-023 90 vs 80 ký tự) | **≤ 80 grapheme.** | `DEC-010`, `DEC-101`; rule `I18N-LEN` F05 đã merge giữ nguyên; BR-023 sửa ở đợt sync. |
| **Q-U05-04** (`tooltip_get` kiểu cũ) | **Không dùng, không thêm IPC.** | `DEC-104` đã bỏ `tooltip_get`/`guide_*`; payload `onboarding_*` thuộc U07. |
| **Q-U05-05** (F1 lần 2 vs `Shift+F1`) | **F1 lần 1 = tầng 2; F1 khi tầng 2 đang hiện = tầng 3.** Không `Shift+F1`, không cờ cấu hình. Cài ở `controller.ts` (`keyDown("F1")` khi `phase === "l2"` → `openGuide()`). | `DEC-101`. Cộng thêm vào hành vi F05 (REQ-F05-13 không định nghĩa F1 ở tầng 2) → không cần CHG F05; test hồi quy `controller.test.ts` bắt buộc xanh (T-U05-05). |
| **Q-U05-06** (đảo chiều catalog) | **`locales/*.json` là nguồn; `04_TOOLTIP_CONTENT_CATALOG.md` sinh bằng `pnpm help:catalog`, CI kiểm đồng bộ;** ghi chú trend ở `locales/_notes/vi.notes.json` (không đóng gói). | `DEC-101`; T-U05-09 bỏ điều kiện chờ. |
| **Q-U05-07** (nhãn phần vs 4 trường con) | **Giữ schema 4 trường `DEC-007`, tách `tooltip_long` theo nhãn `common.tooltip.{when,typical,pitfall}` + `:`.** Không viết lại toàn bộ catalog; T-U05-10 chỉ sửa mục `HELP-LONG-STRUCT` báo. | Không đổi `ToolKey`/rule F05; lúc duyệt 170/190 tool-leaf vi và en đã đúng mẫu. Nhãn en sẵn có "Typical values"/"Watch out" — không đổi chữ. |
| **Q-U05-08** (chủ sở hữu/license media) | **PM (A), Content/Trend Curator (R), UX Lead duyệt.** Chỉ ảnh CC0-1.0 hoặc ảnh nội bộ có model release (lưu ngoài repo); cấm ảnh khách hàng/người dùng, ảnh web không rõ license. Mỗi tệp có mục `{source, license, releaseRef?}` trong `tools/help-media/sources.json`; rule mới **`HELP-MEDIA-SOURCE` (E)**. | Phương án thận trọng theo Hiến chương 8.1 và CLAUDE.md ("không dùng asset không rõ license"). Thêm vào REQ-U05-07/-13, AC-U05-07, `help-lint-rules.md`, `content-workflow.md`, T-U05-08/-11. |

## 2. Đồng bộ với mã đã merge & spec Approved

- **Chuỗi i18n:** bỏ key mới `common.tooltip.disabled_reason_prefix` — dùng `common.tooltip.disabled_reason` (ICU `{reason}`, đã có vi/en); bỏ `common.tooltip.untranslated` — dùng `common.guide.untranslated` của U06. `common.tooltip.typical`/`pitfall` đã khớp chữ nhãn phần (vi/en).
- **Sửa anchor (spec §6):** chỉ dùng anchor có thật (Q-U03-05/CHG-0022): 11 key `edit.basic.{exposure…saturation}` `#can-bang-trang` → `03-chinh-sua-co-ban#tong`; `edit.basic.auto` → `#phoi-sang-va-tone`; key WB giữ `#can-bang-trang`. Anchor tệp không tồn tại P06/P09/P10 đã sửa ở T-F05-05.
- **Phím tắt (REQ-U05-15, plan §2.2/§2.4, `HELP-SHORTCUT`):** U01 không có `chordFor`/`ShortcutDescriptor.helpKey`; dùng `ShortcutRegistry.listActions()` và `ShortcutAction.toolKey` (`shell_types.ts`); dump `build/shortcuts.json` = `actionId, keys, toolKey`.
- **CI (AC-U05-15, T-U05-12):** không có `.github/workflows/ci.yml`/job `i18n`; `pnpm i18n:check` chạy ở job `web` của `pr.yml` → artifact/ngưỡng gắn vào đó.
- **Media path:** UI là Vite thuần (không SvelteKit) → `ui/public/assets/help/**` (URL `assets/help/…`, khớp `help-media.schema.json`), thay `ui/static/…`.
- **F05 Approved:** `emitHelpKeys` (ESLint `require-help-key`) và slot thân `HelpTip` cần CHG cộng thêm — T-U05-02 tạo CHG và chờ duyệt (bỏ điều kiện "nếu F05 đã Approved").
- **Không thêm dependency:** T-U05-01 thay fast-check (không có trong `package.json`) bằng bảng fixture.
- **`tasks.md`:** đồ thị phụ thuộc viết lại cho khớp `Depends` (mọi id tồn tại: `T-F05-03/06/10/12`, `T-U01-03/04`); T-U05-05 thêm `controller.ts`/`controller.test.ts` vào `Files`; 13 task giữ `Todo`, có Routing + Test trước.

## 3. Rủi ro còn lại

1. **CHG F05 (T-U05-02)** chặn T-U05-04 trở đi tới khi được duyệt (slot `HelpTip` chưa có trong hợp đồng F05; `HelpTip.svelte` T-F05-12 chưa merge).
2. **Phím F1 toàn cục:** U01 (Draft) gán `F1` = `shell.guide`; thứ tự xử lý F1 giữa controller tooltip và dispatcher U01 phải chốt khi duyệt U01 (tooltip đang hiện ưu tiên).
3. **Anchor en:** `#tong` chưa có trong `user-guide/en/03-chinh-sua-co-ban.md`; `HELP-ANCHOR-EN` là W tới S8 — U06 bổ sung trước string freeze.
4. **Media:** chưa có nguồn ảnh CC0/model release nào; ngưỡng media S5+ phụ thuộc PM cung cấp ảnh.
5. **Phụ thuộc spec Draft:** U01 (`ShortcutRegistry`, `PanelRegistry`), U06 (`common.guide.untranslated`, tầng 3) — đổi khi duyệt ⇒ U05 cập nhật qua CHG.
