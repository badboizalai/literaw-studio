# ADR-008 — Thư viện i18n: Paraglide JS vs i18next
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted (Paraglide JS mặc định; i18next là phương án B)
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Tiếng Việt mặc định, chuyển English **tức thì không restart**, thêm 中文 sau; hàng nghìn chuỗi (tooltip dài, guide); bundle nhỏ; kiểm tra thiếu key tại compile-time; Rust chỉ trả `message_key`.

## Decision
Dùng **Paraglide JS** (inlang) — compile-time, tree-shakable message function có type-safe; locale JSON `locales/vi.json`, `locales/en.json`. Locale đổi runtime bằng `setLocale()` (reactive qua rune store). Nội dung guide (Markdown) tải lazy theo locale. Nếu Paraglide không đáp ứng (ICU nâng cao, lazy-load chunk locale lớn) → chuyển **i18next + ICU** (cùng cấu trúc key, nên migration chỉ đổi adapter). Kích hoạt khi spike T-F05-01 có ≥ 1 mục "không" mà không có workaround sạch (Q-F05-03); khi đó cập nhật ADR này.

## Alternatives
| | Paraglide JS | i18next (+ICU) | svelte-i18n | Lingui |
|---|---|---|---|---|
| Type-safety key | ✔ (generated) | cần typegen | thấp | ✔ |
| Bundle | rất nhỏ (tree-shake) | ~15 KB + resource | ~10 KB | nhỏ |
| Đổi locale runtime | ✔ | ✔ | ✔ | ✔ |
| Plural/ICU | cơ bản → tốt hơn | đầy đủ | ICU | ICU |
| Hệ sinh thái / công cụ dịch | inlang editor | rất lớn (Crowdin, Weblate) | nhỏ | tốt |

## Consequences
- (+) Lỗi thiếu key bị bắt khi build; không chuỗi cứng (lint rule `no-literal-ui-strings`).
- (−) Ít công cụ SaaS dịch hơn i18next → chuẩn hóa export XLIFF/JSON và script `tools/i18n-check`.
- (−) Phải kiểm số/ngày/đơn vị: dùng `Intl` theo locale (vi-VN: dấu phẩy thập phân).
- Quy ước: key theo ID tính năng (không dùng câu tiếng Anh làm key); `message_key` từ Rust ánh xạ trực tiếp.
- Font: Be Vietnam Pro/Inter bundle cục bộ (đủ dấu Việt); khung layout chịu độ dài chuỗi +40% (EN; Hiến chương 5.2, NFR-058; Q-F05-07, thay +30% cũ) / CJK sau này.

## Ghi chú kết quả spike T-F05-01 (2026-12, CHG-010)
> Spike T-F05-01 (nhánh `spike/f05-paraglide`, 2026-12): Paraglide JS 3.5.1 đáp ứng 5/5 tiêu chí trên 767 key thật, với workaround sạch: (a) `@inlang/plugin-icu1` (1.3.12) + bước flatten build-time (plugin chỉ đọc JSON phẳng; `plugin-i18next` cấm vì gộp `_short`/`_long` thành context), (b) plugin cài qua npm pin phiên bản và trỏ đường dẫn cục bộ, không tải CDN, (c) escape ICU cho 2 chuỗi `{name}_{seq:3}` (`export.file.naming.tooltip_long`, `batch.rename.pattern.tooltip_long`, sửa ở T-F05-05). Bundle tra động 45,5 KB gz vs i18next+ICU 66,3 KB gz. Giữ Paraglide (A); i18next vẫn là phương án B.
