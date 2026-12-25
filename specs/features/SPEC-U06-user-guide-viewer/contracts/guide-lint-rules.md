# Rule `pnpm guide:lint` — SPEC-U06

Mức **E** = fail CI; **W** = cảnh báo; "→E@S8" = lỗi từ string freeze (`--sprint S8`). Bước CI thêm ở T-U06-11, khi nội dung hiện có đã sạch lỗi E (lúc duyệt còn 12 mục H2 và 2 mục H3 ở vi thiếu anchor).

| Mã | Mức | Kiểm tra | REQ | TC |
|---|---|---|---|---|
| GUIDE-FM | E | Front-matter hợp lệ `guide-frontmatter.schema.json`; tên tệp `^\d{2}-[a-z0-9-]+\.md$`; `order` duy nhất | REQ-U06-03 | TC-UNIT-GUIDE-002 |
| GUIDE-ANCHOR-MISSING | E | Mọi H2/H3 có `{#id}`; `id` `^[a-z0-9-]+$` | REQ-U06-03 | TC-UNIT-GUIDE-002 |
| GUIDE-ANCHOR-DUP | E | `id` duy nhất trong tệp | REQ-U06-03 | TC-UNIT-GUIDE-002 |
| GUIDE-LINK | E | Link nội bộ trỏ tệp + anchor tồn tại cùng locale (hoặc vi nếu tệp en thiếu) | REQ-U06-19 | TC-UNIT-GUIDE-002 |
| GUIDE-LINK-EXTERNAL | E | Không `http(s):`, `mailto:`, `javascript:`, `data:`, `file:` | REQ-U06-02 | TC-UNIT-GUIDE-001 |
| GUIDE-RAW-HTML | E | Không HTML thô (token `html_block`/`html_inline`) | REQ-U06-02 | TC-UNIT-GUIDE-001 |
| GUIDE-IMG | E | Ảnh tồn tại, WebP, ≤ 200 KB, alt không rỗng | REQ-U06-18 | TC-UNIT-GUIDE-002 |
| GUIDE-TRY | E | Key trong `[[try:…]]` là `toolKey` của panel hoặc của mục trong `manifest.develop.json`, hoặc `i18n` (catalog) của một `path` trong đó | REQ-U06-13, -19 | TC-UNIT-GUIDE-006 |
| GUIDE-RECIPE | E | `{recipe=id}` có tệp; đúng `guide-recipe.schema.json`; path tồn tại trong catalog mọi `sourceKinds`; giá trị trong [min,max]; `nameKey` = `common.guide.recipe.<id>` và có ở vi/en | REQ-U06-17 | TC-UNIT-GUIDE-007 |
| GUIDE-SHORTCUT-SCOPE | E | `scope` của `[[shortcuts:…]]` xuất hiện trong `ui/src/lib/shell/registry/shortcuts.default.json` (hiện có `global`, `library`, `edit`) | REQ-U06-23 | TC-UNIT-GUIDE-009 |
| GUIDE-PARITY | W (→E@S8, mọi tệp) | Tệp en cùng tên; tập anchor en ⊇ tập anchor vi | REQ-U06-21 | TC-UNIT-GUIDE-008 |
| GUIDE-COUNT | E@S8 | Số mục H2 vi có `{#id}` ≥ 40 (DEC-102) | REQ-U06-20 | TC-UNIT-GUIDE-008 |
| GUIDE-TOOLTIP-DEPTH | W (→E@S8) | ≥ 90 % `guide_anchor` trỏ mục có ≥ 200 ký tự văn bản | REQ-U06-20 | TC-UNIT-GUIDE-008 |
| GUIDE-MODULE-ANCHOR | E | Mọi anchor trong `moduleAnchors.ts` tồn tại ở vi | REQ-U06-04 | TC-UNIT-GUIDE-003 |
| GUIDE-SIZE | E | `search-index.json` ≤ 1 MB/locale; tổng guide ≤ 15 MB | §5 spec | TC-UNIT-GUIDE-008 |

Báo cáo `--report`: `guide-coverage.{json,md}` (số bài, parity, độ sâu anchor tooltip) đính artifact CI cạnh `help-coverage` của U05.
