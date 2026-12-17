---
id: PLAN-U06
spec: SPEC-U06
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-U06

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | Đạt | Tài sản tĩnh trong gói; lint chặn link ngoài; không đếm lượt đọc. |
| 2 Không phá hủy | Đạt | "Áp dụng công thức" = 1 patch có History, hoàn tác được. |
| 3.4 Không treo UI | Đạt | Tìm kiếm trong Web Worker; chỉ mục nạp lười. |
| 5 i18n | Đạt | Chuỗi giao diện qua `t()`; nội dung theo locale; dự phòng vi có nhãn. |
| 6.2 Hướng dẫn | Đạt | Mục tiêu chính. |
| 11 A11y | Đạt | combobox/listbox, heading, `lang` theo nội dung, zoom 200 %. |
| 12.1 Không crash | Đạt | Anchor/tệp thiếu → dự phòng; công thức sai → nút vô hiệu. |
| 13 SDD | Đạt | Schema + rule trước code. |

## 2. Thiết kế
### 2.1 Vị trí mã
```
tools/guide-build/            # build + lint (Node/TS), plugin markdown-it, MiniSearch serialize
  src/{build.ts,render/*.ts,index.ts,lint/*.ts,report.ts}
  tests/{fixtures/**,queries.vi.json,queries.en.json}
ui/src/lib/guide/
  GuideDrawer.svelte          # ngăn kéo (slot drawer của shell U01)
  GuidePage.svelte            # {@html} trang đã làm sạch + hydrate nút try/recipe/shortcuts
  GuideSearch.svelte          # combobox
  guideNav.svelte.ts          # GuideNav: lịch sử, locale, offsetRatio
  guideAssets.ts              # fetch toc/page (cache Map theo buildHash+locale)
  guideSearch.worker.ts       # MiniSearch.loadJSON + search + highlight map
  tryResolver.ts              # toolKey → PanelRegistry → TryResolution
  recipe.ts                   # tải recipe, validate với catalog runtime, format theo ParamMeta
  moduleAnchors.ts
ui/src/lib/text/fold.ts       # từ U01 (T-U01-11) — dùng lại, không chép
```
### 2.2 Luồng mở
`help:open-guide` (F05) / menu / F1 / `guide://` → `guideNav.open(ref)` → `guideAssets.page(locale, file)` (fetch `/guide/<locale>/pages/<file>.html`; nếu `toc` đánh dấu thiếu → vi + cờ `fallback`) → `GuidePage` gán HTML, chờ `tick()`, `scrollIntoView({block:'start'})` heading + `focus({preventScroll:true})`. Hydrate: `querySelectorAll('[data-guide-try]')` → gắn handler + nhãn + `use:help` key `common.guide.try`; tương tự recipe/shortcuts. HTML được coi là không tin cậy mức thấp: đã qua allowlist build + CSP.
### 2.3 Đổi locale
Lưu `{ref, offsetRatio}` (vị trí cuộn trong mục giữa heading hiện tại và heading kế) → nạp trang locale mới → cuộn tới cùng anchor + `offsetRatio × chiều cao mục`. Worker tìm kiếm nạp chỉ mục locale mới, chạy lại truy vấn.
### 2.4 Dùng thử
`tryResolver(toolKey)`: `PanelRegistry.findByToolKey(key)` (cần API tra ngược — nếu U01 chưa có, thêm hàm thuần trong `tryResolver.ts` duyệt `list()`); kiểm `requiresImage`/`disabledReasonKey`; `shell.navigate(module)`; nếu `panel.minLevel > level` → `PanelRegistry.revealTemporarily(panelId)` (U01 có `hiddenEdits/revealLevel` — tạm hiện là API mới cần CHG nhỏ nếu U01 Approved) → focus phần tử `[data-help-key="<key>"]` → lớp `guide-try-highlight` 2 s.
### 2.5 Công thức
`recipe.ts`: tải JSON (đóng gói trong `ui/static/guide/recipes/`), lấy `dev_param_catalog(sourceKind)` từ catalogStore U03, xác thực path + khoảng; hiển thị dòng "Nhãn giá trị đơn vị" bằng formatter của U03 (`ControlFactory` thang/định dạng); áp: `dev_set_params({sessionId, patch, label: t(nameKey)})`; toast `common.guide.recipe_applied` + Hoàn tác (gọi `dev_undo`).

## 3. Contracts
- `contracts/guide_types.ts`, `guide-build.md`, `guide-lint-rules.md`, `guide-recipe.schema.json`, `guide-frontmatter.schema.json`.
- Phụ thuộc mới vào package: `markdown-it` (MIT), `minisearch` (MIT) — devDependency build (markdown-it) và dependency runtime (minisearch); kiểm license trong `pnpm licenses`.
- Có thể cần thay đổi U01: slot drawer, `PanelRegistry.revealTemporarily` — CHG nếu U01 đã Approved (T-U06-08).

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit build/lint | render an toàn, anchor, link, ảnh, try, recipe, parity, count, size | TC-UNIT-GUIDE-001, -002, -006, -007, -008, -009 |
| Unit search | fold, golden truy vấn vi/en, cụm, tô sáng | TC-UNIT-UI-005, TC-UNIT-GUIDE-004 |
| Unit UI | nav/lịch sử/độ rộng, fallback, i18n | TC-UNIT-GUIDE-003, -005, -010 |
| E2E | mọi `guide_anchor`, fallback en, tìm bàn phím, đổi locale giữ vị trí, đóng/focus, try, recipe + undo, a11y, offline | TC-E2E-004, TC-E2E-016, TC-E2E-021, TC-E2E-GUIDE-001…008 |
| Perf | mở guide, tìm kiếm Tier C | TC-PERF-GUIDE-001, -002 |

## 5. Rollout
- S6–S7 (sớm hơn S8 để U05 có đích tầng 3): build + viewer + tìm kiếm; S8: try/recipe/shortcuts, ngưỡng nội dung, string freeze.
- Đổi tên tệp en theo Q-U06-01 trong cùng PR với T-U06-11 (nội dung).
- Không dữ liệu người dùng; `settings.ui.guide_width` mặc định 400.

## 6. Rủi ro
- Hiệu năng `{@html}` trang dài (bài 03 ~ 10 KB) — không đáng kể; ảnh lazy.
- Worker trong Tauri/WebView2: Vite worker bundling với CSP `worker-src 'self'` — kiểm sớm ở T-U06-04.
- Ánh xạ vị trí tô sáng fold ↔ gốc với ký tự tổ hợp — test fast-check.
