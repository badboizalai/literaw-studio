# Nhóm rule `HELP-*` cho `pnpm i18n:check` — SPEC-U05

Thêm vào `tools/i18n-check` của SPEC-F05 (cùng parser có vị trí, cùng định dạng `--json` cho CI annotation). Không lặp rule F05: thiếu key/rỗng/độ dài/NFC/placeholder/anchor vi do `I18N-*` xử lý. Đầu vào thêm: `build/help-keys.json` (REQ-U05-14), `ui/public/assets/help/**` (+ `tools/help-media/sources.json`), `docs/05-ux/user-guide/{vi,en}/*.md`, `ShortcutRegistry` dump (`build/shortcuts.json` = `listActions()` → `actionId, keys, toolKey`, U01), `docs/05-ux/04_TOOLTIP_CONTENT_CATALOG.md`.
Mức **E** = fail CI; **W** = cảnh báo; "→E@S8" = thành lỗi từ string freeze S8.

## 1. Rule
| Mã | Mức | Kiểm tra | REQ | TC |
|---|---|---|---|---|
| HELP-UI-KEY | E | Mỗi key trong `help-keys.json` tồn tại là tool-leaf (4 trường) ở vi và en | REQ-U05-01, -14 | TC-UNIT-HELP-001 |
| HELP-LONG-STRUCT | W (→E@S8 cho tier oneclick/basic) | `tooltip_long` tách được 4 phần theo nhãn `common.tooltip.{when,typical,pitfall}` + `:`; thứ tự đúng; mỗi phần ≥ 10 grapheme | REQ-U05-04 | TC-UNIT-HELP-005 |
| HELP-ANCHOR-EN | W (→E@S8) | `guide_anchor` tồn tại ở `user-guide/en/<file>.md` với cùng `{#anchor}` | REQ-U05-10 | TC-UNIT-HELP-009 |
| HELP-ANCHOR-FORMAT | E | `^[0-9]{2}-[a-z0-9-]+#[a-z0-9-]+$`; giống hệt giữa vi và en cho cùng key | REQ-U05-10 | TC-UNIT-HELP-009 |
| HELP-ANCHOR-SEMANTIC | W | Nhãn control (đã fold dấu, bỏ stop-word) xuất hiện trong tiêu đề heading đích, `keywords` front-matter, hoặc 300 ký tự đầu mục; nếu không → cảnh báo. Bỏ qua key có trong `locales/_help_anchor_reviewed.json` | REQ-U05-11 | TC-UNIT-HELP-010 |
| HELP-SHORTCUT | W | Mẫu phím trong `tooltip_*` (`Phím( tắt)?: X`, `Key: X`, `Shortcut: X`) khớp `keys` của action có `toolKey` = key tooltip trong `shortcuts.json` | REQ-U05-15 | TC-UNIT-HELP-004 |
| HELP-NO-URL | E | Không có `https?://` hoặc `www.` trong `tooltip_*` (allowlist rỗng ở MVP) | REQ-U05-21 | TC-UNIT-HELP-012 |
| HELP-MEDIA-FORMAT | E | Tệp trong `assets/help/` là WebP (magic `RIFF....WEBP`) | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-SIZE | E | ≤ 81 920 byte/tệp | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-DIM | E | 240×150 (`@2x`: 480×300) | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-LOOP | E | Animated: loop count = 2, thời lượng ≤ 3 000 ms; có `.poster.webp` | REQ-U05-06, -07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-ORPHAN | W | Tên tệp (bỏ `.webp`, `@2x`, `.poster`) phải là tool-leaf tồn tại | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-BUDGET | E | Tổng `assets/help/**` ≤ 8 MiB | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-MEDIA-SOURCE | E | Mỗi tệp trong `assets/help/` có mục trong `tools/help-media/sources.json` với `license` ∈ {`CC0-1.0`, `internal-model-release`} (DEC-101, CHG-0030; Hiến chương 8.1) | REQ-U05-07 | TC-UNIT-HELP-007 |
| HELP-CATALOG-SYNC | E | `04_TOOLTIP_CONTENT_CATALOG.md` == đầu ra `pnpm help:catalog` (so byte sau chuẩn hóa xuống dòng) | REQ-U05-02 | TC-UNIT-HELP-002 |
| HELP-COVERAGE | E | Tỉ lệ trong báo cáo ≥ ngưỡng sprint (§3) | REQ-U05-22 | TC-UNIT-HELP-013 |

## 2. Tách nhãn phần (`parseLong`)
1. Chuẩn hóa NFC; tìm lần xuất hiện đầu tiên của `"<when>:"`, `"<typical>:"`, `"<pitfall>:"` (so khớp không phân biệt hoa/thường, sau dấu `.`/xuống dòng/đầu chuỗi).
2. Đúng thứ tự what < when < typical < pitfall; thiếu một nhãn → phần đó `undefined`; không có nhãn nào → `unstructured=true`.
3. Bỏ khoảng trắng hai đầu mỗi phần; giữ `**đậm**` và `\n`.

## 3. Ngưỡng phủ theo sprint (HELP-COVERAGE)
| Sprint | 4 trường vi | 4 trường en | Anchor vi hợp lệ | Anchor en hợp lệ | Media (key Tier 1) |
|---|---|---|---|---|---|
| S4 | 100 % key UI hiện có | 100 % | 100 % | ≥ 30 % | — |
| S5–S6 | 100 % | 100 % | 100 % | ≥ 60 % | ≥ 20 % |
| S7 | 100 % | 100 % | 100 % | ≥ 85 % | ≥ 50 % |
| S8 (string freeze) | 100 % | 100 % | 100 % | 100 % | ≥ 80 % (đề xuất; FR-168 là v1) |

"Key UI hiện có" = tập trong `help-keys.json` của commit; key tham số chưa có UI không tính.

## 4. Báo cáo
`help-coverage.json` theo `HelpCoverageReport` (`help_types.ts`) + `help-coverage.md` (bảng theo module, ≤ 200 dòng) đính artifact CI; PR comment tóm tắt khi tỉ lệ giảm.
