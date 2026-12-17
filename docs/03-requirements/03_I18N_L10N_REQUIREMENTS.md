# 03 — Yêu cầu Quốc tế hóa & Bản địa hóa (i18n/L10n)

| Mục | Nội dung |
|---|---|
| Mục đích | Quy định kiến trúc, quy ước đặt key, định dạng, font, kiểm thử và quy trình dịch cho UI, tooltip và sổ hướng dẫn |
| Phạm vi | Toàn bộ chuỗi hiển thị cho người dùng; locale vi (mặc định), en, zh (tương lai) |
| Chủ sở hữu | Frontend/UX Engineer + BA |
| Trạng thái | Draft v0.1 |
| Liên kết liên quan | 01_SRS_FUNCTIONAL.md (module Internationalization, Tooltip), 02_NFR.md (loc.*), ../02-ba/05_GLOSSARY.md, ../PROJECT_BRIEF.md |

## 1. Nguyên tắc
| ID | Nguyên tắc |
|---|---|
| I18N-P01 | **Tiếng Việt mặc định**; English chuyển tức thì (không restart, ≤ 200 ms); kiến trúc cho phép thêm 中文 mà không sửa logic. |
| I18N-P02 | **Không hardcode chuỗi** hiển thị trong code (Svelte, TS, Rust). Chuỗi từ Rust (lỗi, log hiển thị cho người dùng) dùng mã lỗi + key, giao diện render theo locale. |
| I18N-P03 | Mỗi tool/control có đủ **bốn loại nội dung**: label, tooltip ngắn, tooltip dài, bài hướng dẫn (guide). |
| I18N-P04 | Thuật ngữ theo 05_GLOSSARY.md; thay đổi thuật ngữ phải sửa glossary trước. |
| I18N-P05 | Ngôn ngữ nguồn (source of truth): **vi** (do đội BA viết); en dịch từ vi có review; zh dịch sau, có bản ngữ review. |
| I18N-P06 | Tách nội dung: `locales/*.json` (UI), `guide/<lang>/*.md` (sổ hướng dẫn), `presets/i18n` (tên/mô tả preset). |

## 2. Kiến trúc kỹ thuật (tuân theo stack đã chốt)
- Thư viện: **Paraglide JS** hoặc **i18next** (chọn ở ADR); file `locales/vi.json`, `locales/en.json` (mở rộng `zh.json`).
- Định dạng thông điệp: **ICU MessageFormat** (plural, select, number, date).
- Chuyển ngôn ngữ runtime qua store (Svelte) và sự kiện IPC để Rust cập nhật chuỗi hệ thống (menu native, thông báo, dialog).
- Chuỗi hệ thống (installer NSIS): tệp ngôn ngữ riêng vi/en.
- Locale được **nhúng** vào bundle (offline); không tải từ mạng.
- Fallback: locale người dùng → en → hiển thị key (dev) / chuỗi en (prod).

## 3. Quy ước đặt key
Cú pháp: `<module>.<tool>.<field>.<kind>` (schema (b), khớp `03_TOOLTIP_SYSTEM_SPEC §5` + `locales/*.json`; Q-F05-01, Q-F00-Q3) — chữ thường, `.` phân cấp, `_` cho phép trong segment (snake_case), **không dùng chuỗi tự nhiên làm key**.

| Kind | Ý nghĩa | Giới hạn | Ví dụ |
|---|---|---|---|
| `.label` | Nhãn hiển thị | ≤ 28 ký tự (vi) | `develop.basic.exposure.label` = "Phơi sáng" |
| `.tooltip_short` | Tooltip ngắn (hover 0,4 s) | ≤ 80 ký tự (Q-F05-02) | `develop.basic.exposure.tooltip_short` |
| `.tooltip_long` | Tooltip chi tiết (hover 1,2 s / Shift) | ≤ 600 ký tự; có cấu trúc | `develop.basic.exposure.tooltip_long` |
| `.guide_anchor` | Id bài hướng dẫn liên kết | 1 id/bài | `develop.basic.exposure.guide_anchor` = `guide.develop.exposure` |
| `.placeholder`/`.hint` | Gợi ý trường nhập | ≤ 60 | `export.naming.template.hint` |
| `common.error.<code_snake>` | Thông báo lỗi (Q-F04-01; bảng đổi tên ở `05_API_CONTRACTS §2`) | Kèm mã lỗi | `common.error.raw_decode` |
| `.confirm` | Hộp xác nhận | | `common.history.resetAll.confirm` (Q-F05-09) |
| `.unit` | Đơn vị | | `develop.basic.exposure.unit` = "EV" |

**Ví dụ file `vi.json` (trích):**
```json
{
  "develop.basic.exposure.label": "Phơi sáng",
  "develop.basic.exposure.tooltip_short": "Làm ảnh sáng hoặc tối hơn toàn bộ.",
  "develop.basic.exposure.tooltip_long": "**Phơi sáng (Exposure)** thay đổi độ sáng tổng thể theo đơn vị EV. Dùng khi ảnh thiếu/thừa sáng. Gợi ý: -0,3 đến +0,7 cho ảnh bình thường. Lỗi thường gặp: kéo quá cao làm cháy vùng sáng; hãy kết hợp Vùng sáng (Highlights).",
  "develop.basic.exposure.guide_anchor": "guide.develop.exposure",
  "library.grid.count": "{count, plural, =0 {Không có ảnh} other {# ảnh}}"
}
```
Cấu trúc nội dung `tooltip_long` (bắt buộc): (1) Là gì; (2) Khi nào dùng; (3) Giá trị gợi ý (theo ngữ cảnh/profile); (4) Lỗi thường gặp; (5) Phím tắt (nếu có).

**Danh sách module:** theo `03_TOOLTIP_SYSTEM_SPEC §5` (`edit`, `view`, …, `common`; Q-F05-02). Lỗi và lịch sử dùng namespace `common.*` (Q-F04-01, Q-F05-09).

## 4. Plural, giới tính, ghép chuỗi
- Dùng ICU `plural` cho số lượng. Tiếng Việt không có dạng số nhiều nhưng vẫn khai báo `other`. Tiếng Anh cần `one`/`other`. Tiếng Trung chỉ `other`.
- Không ghép chuỗi bằng `+`; dùng placeholder có tên (`{name}`, `{count}`).
- Tránh chuỗi chứa HTML; dùng thẻ giản lược cho đậm/nghiêng (`<b>`) được xử lý an toàn.

## 5. Định dạng số, ngày, đơn vị
| Mục | vi | en | zh |
|---|---|---|---|
| Số thập phân | `1.234,5` | `1,234.5` | `1,234.5` |
| Ngày ngắn | `dd/MM/yyyy` | `MM/dd/yyyy` | `yyyy/MM/dd` |
| Giờ | 24 giờ `14:30` | 12/24 giờ theo hệ thống | 24 giờ |
| Kích thước tệp | MB/GB (dùng Intl, base 1024 hiển thị KB/MB/GB) | cùng | cùng |
| Tiền tệ | VND `1.490.000 ₫` | theo vùng | CNY |
Dùng `Intl.*` của trình duyệt (webview) và thư viện ICU phía Rust cho log/xuất file; đơn vị khoa học (EV, px, MP, ms) không dịch.

## 6. Font & hiển thị tiếng Việt
- Font UI ưu tiên: **Inter** (hỗ trợ dấu Việt) hoặc **Be Vietnam Pro**; fallback `Segoe UI`, `system-ui`. Kiểm tra mọi ký tự `ắằẳẵặấầẩẫậếềểễệốồổỗộớờởỡợứừửữự` ở đủ kích thước 11–16 px.
- Line-height ≥ 1,4 để dấu chồng (stacked diacritics) không bị cắt; không dùng `overflow:hidden` cố định chiều cao cho nhãn.
- Dùng **Unicode NFC** cho mọi chuỗi; kiểm tra normalize khi nhập.
- Font zh (tương lai): Noto Sans SC; font CJK được tải theo yêu cầu để giữ gọn bundle (≤ +3 MB).
- Tìm kiếm không dấu: chuẩn hóa Unicode loại dấu khi so khớp ("khu vuc sang" khớp "Vùng sáng").

## 7. Mở rộng văn bản (text expansion)
| Cặp ngôn ngữ | Mức mở rộng điển hình | Quy tắc thiết kế |
|---|---|---|
| en → vi | +15% đến +40% | Nhãn slider tối đa 28 ký tự; ellipsis + tooltip khi vượt |
| en → zh | −30% đến −50% | Chừa khoảng cho chữ lớn hơn (font cao hơn) |
| vi → en | −10% đến −25% | Không ép chiều rộng cố định |
Layout dùng flex/grid co giãn; không phụ thuộc chiều dài chuỗi. Kiểm thử bằng **pseudo-locale** (`vi-XA`: +40% độ dài, có dấu) — NFR loc.fit.

## 8. Sổ hướng dẫn & preset đa ngôn ngữ
- Bài hướng dẫn: Markdown + front-matter `id`, `title`, `related`, `tools[]`; thư mục `guide/vi/`, `guide/en/`; hình ảnh trước/sau dùng chung (không chứa chữ nhúng).
- Ảnh/GIF không chứa văn bản nhúng; nếu cần chú thích → SVG overlay có thể i18n.
- Preset: `name: { vi, en, zh }`, `description: { vi, en }`, `tags`; thiếu locale → fallback en.
- Trend pack: tên ngữ cảnh ("Hợp/Không hợp") đa ngôn ngữ.

## 9. Lint & kiểm thử
| ID | Yêu cầu | Công cụ |
|---|---|---|
| I18N-T01 | Chặn chuỗi hardcode trong `.svelte/.ts` (rule ESLint tùy chỉnh `no-literal-ui-string`) | ESLint |
| I18N-T02 | So khớp key: mọi key trong `vi.json` phải có trong `en.json` và ngược lại | Script CI `i18n-check` |
| I18N-T03 | Kiểm tra placeholder/ICU hợp lệ, cùng biến giữa các locale | Script CI |
| I18N-T04 | Quy ước key (regex `^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$`, cho phép `_`; Q-F00-Q3) và đuôi bắt buộc `.label/.tooltip_short/.tooltip_long/.guide_anchor` cho control (DEC-007) | Script CI |
| I18N-T05 | Giới hạn độ dài `.label` (≤ 28 vi) và `.tooltip_short` (≤ 80; Q-F05-02) | Script CI |
| I18N-T06 | Thuật ngữ bắt buộc từ glossary (kiểm tra danh sách từ cấm: "exposure" trong vi.json, v.v.) | Script CI |
| I18N-T07 | Chụp ảnh màn hình mọi màn hình chính ở vi/en/pseudo, so sánh visual regression (Playwright) | Playwright |
| I18N-T08 | Chuyển locale runtime: test E2E 100% chuỗi đổi | tauri-driver |
| I18N-T09 | Test Unicode: dữ liệu vi có dấu trong tên file/đường dẫn | Integration |

## 10. Quy trình dịch (Translation workflow)
1. **Author (BA/UX)** thêm key vào `vi.json` (kèm ngữ cảnh/ảnh chụp trong PR).
2. CI chạy `i18n-check`; key mới ở `en.json` mặc định `"@todo"` — **chỉ trên nhánh tính năng; main luôn sạch** (Q-F05-05, TC-UNIT-I18N-002).
3. **Dịch en:** dịch viên/Engineer + review song ngữ (SLA 3 ngày làm việc).
4. **Review thuật ngữ:** đối chiếu 05_GLOSSARY.md; Trend Curator duyệt thuật ngữ màu/retouch.
5. **Screenshot review:** QA chạy suite chụp ảnh vi/en/pseudo, người review kiểm tra tràn, dấu bị cắt.
6. **Freeze:** trước release 1 sprint đóng băng chuỗi (string freeze); ngoại lệ cần PM duyệt.
7. **Zh (v2):** thuê bản ngữ, dùng cùng quy trình; bổ sung font và test CJK.
Công cụ: dùng file JSON trực tiếp trong git (không cần TMS ở MVP); cân nhắc Weblate/Crowdin nếu mở cộng đồng.

## 11. Truy vết
| Yêu cầu | FR liên quan | NFR liên quan |
|---|---|---|
| Chuyển ngôn ngữ runtime | FR-156, FR-157 | NFR-014 |
| File locale + ICU | FR-158, FR-159 | NFR-057 |
| Lint | FR-160 | NFR-057, NFR-062 |
| Font tiếng Việt | FR-161 | NFR-059 |
| Fallback | FR-162 | — |
| Thuật ngữ | FR-163 | NFR-060 |
| Tooltip/Guide | FR-164, FR-165, FR-166 | NFR-056 |
