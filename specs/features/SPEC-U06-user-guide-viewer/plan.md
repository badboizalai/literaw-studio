---
id: PLAN-U06
spec: SPEC-U06
status: Approved
version: 0.2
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
tools/guide-build/            # package workspace: build + lint (Node/TS), plugin markdown-it, MiniSearch serialize
  src/{build.ts,cli.ts,vite.ts,frontmatter.ts,render/*.ts,index.ts,lint/*.ts,report.ts}
  tests/{fixtures/**,queries.vi.json,queries.en.json}
ui/src/lib/guide/
  GuideDrawer.svelte          # ngăn kéo, con của vùng `right` trong AppShell
  GuidePage.svelte            # {@html} trang đã làm sạch + hydrate nút try/recipe/shortcuts
  GuideSearch.svelte          # combobox
  guideNav.svelte.ts          # GuideNav: lịch sử, locale, offsetRatio
  guideAssets.ts              # fetch toc/page (cache Map theo buildHash+locale)
  guideSearch.worker.ts       # MiniSearch.loadJSON + search + highlight map
  tryResolver.ts              # toolKey → manifest Develop + PanelRegistry.visible → TryResolution
  recipe.ts                   # tải recipe, validate với catalog runtime, format theo ParamMeta
  moduleAnchors.ts
ui/src/lib/text/fold.ts       # từ U01 (T-U01-11, đã merge) — dùng lại, không chép
```
### 2.2 Luồng mở
`help:open-guide` (F05; menu, nút Trợ giúp và banner của shell đã phát sự kiện này) / F1 / `guide://` trong trang → `guideNav.open(ref)` → `guideAssets.page(locale, file)` (fetch `/guide/<locale>/pages/<file>.html`; nếu `toc` đánh dấu thiếu → vi + cờ `fallback`) → `GuidePage` gán HTML, chờ `tick()`, `scrollIntoView({block:'start'})` heading + `focus({preventScroll:true})`. Hydrate: `querySelectorAll('[data-guide-try]')` → gắn handler + nhãn + `use:help` key `common.guide.try`; tương tự recipe/shortcuts. HTML đã qua allowlist lúc build và CSP; `{@html}` cần một dòng tắt `svelte/no-at-html-tags` có ghi lý do nếu rule này bật.

**F1 (REQ-U06-25):** controller F05 nghe `keydown` ở pha capture. Ngăn guide nghe ở pha bubble trên `window`: nếu `helpController.state.phase` là `l2`, hoặc vừa nhận `help:open-guide` trong cùng lần nhấn, thì bỏ qua; còn lại mở `moduleAnchors[module]`. Không sửa `controller.ts`.

**Bố cục (REQ-U06-12):** `docked = bề rộng cửa sổ − panel trái − panel phải − ngăn ≥ 480`. Đủ → cột `right` rộng thêm bằng ngăn; thiếu → ngăn định vị tuyệt đối trên panel phải, nội dung panel đặt `inert`. Vùng `right` vẫn nhận focus nên `F6` không đổi. Phím không kèm `Ctrl`/`Alt` (trừ F1, F6, Shift+F6) dừng lan truyền ở ngăn, vì `AppShell` nghe `keydown` trên `window`.
### 2.3 Đổi locale
Lưu `{ref, offsetRatio}` (vị trí cuộn trong mục giữa heading hiện tại và heading kế) → nạp trang locale mới → cuộn tới cùng anchor + `offsetRatio × chiều cao mục`. Worker tìm kiếm nạp chỉ mục locale mới, chạy lại truy vấn.
### 2.4 Dùng thử
`tryResolver(toolKey)`: tìm trong `manifest.develop.json` theo `toolKey` của panel hoặc của mục, hoặc theo `path` có `ParamMeta.i18n = toolKey` → panel. Mức cần = mức cao hơn giữa `PanelDescriptor.minLevel` và `ParamMeta.tier`. Kiểm theo thứ tự: có ảnh mở → panel đã đăng ký (`PanelRegistry.visible("edit", "advanced", "right")`; riêng `edit.oneclick` hỏi ở mức `oneclick`) → panel và control hiện ở mức hiện tại. Đạt → đóng ngăn nếu đang phủ, `setModule("edit")`, `tick()`, `scrollIntoView` + focus phần tử `[data-help-key="<key>"]` (`Slider`, `Toggle`, `ColorWheel` của U03 đã gắn `use:help` nhưng chưa có thuộc tính này; T-U06-08 thêm, đúng AC-U05-01), lớp `guide-try-highlight` 2 s. Không cần API mới ở U01; tạm hiện panel ẩn hoãn sau v1.
### 2.5 Công thức
`recipe.ts`: tải JSON ở `/guide/recipes/<id>.json`, lấy catalog bằng `loadDevelopCatalog` (U03), kiểm path + khoảng; hiển thị dòng "Nhãn giá trị đơn vị" bằng `controlFactory` + `formatNumeric` (U03). Áp: `commands.devSetParams(sessionId, patch, nameKey, null)`; toast `toasts.show({messageKey: "common.guide.recipe_applied", params: {name: t(nameKey)}, severity: "info", undo})` với `undo` gọi `devUndo`. Chưa có ảnh mở thì không có catalog: hiển thị mô tả chữ, nút vô hiệu.

## 3. Contracts
- `contracts/guide_types.ts`, `guide-build.md`, `guide-lint-rules.md`, `guide-recipe.schema.json`, `guide-frontmatter.schema.json`.
- Phụ thuộc mới vào package: `markdown-it` (MIT) ở `tools/guide-build`; `minisearch` (MIT) ở `tools/guide-build` và `ui`, cùng phiên bản ghim (chỉ mục tuần tự hóa phụ thuộc phiên bản). Kiểm license bằng `pnpm licenses list` khi thêm.
- Không đổi hợp đồng của spec Approved nào. `settings.ui.guide_width` đi qua `extra` của `UiSettings`; nếu sau này cần trường có kiểu thì mở CHG cho U01.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit build/lint | render an toàn, anchor, link, ảnh, try, recipe, parity, count, size | TC-UNIT-GUIDE-001, -002, -006, -007, -008, -009 |
| Unit search | fold, golden truy vấn vi/en, cụm, tô sáng | TC-UNIT-UI-005, TC-UNIT-GUIDE-004 |
| Unit UI | nav/lịch sử/độ rộng, fallback, i18n | TC-UNIT-GUIDE-003, -005, -010 |
| E2E | mọi `guide_anchor`, fallback en, tìm bàn phím, đổi locale giữ vị trí, đóng/focus, try, recipe + undo, a11y, offline | TC-E2E-004, TC-E2E-016, TC-E2E-021, TC-E2E-GUIDE-001…008 |
| Perf | mở guide, tìm kiếm Tier C | TC-PERF-GUIDE-001, -002 |

## 5. Rollout
- Thứ tự: build + lint → sửa nội dung (T-U06-11) và dịch en (T-U06-14, -15) chạy song song với trình xem → try/recipe/shortcuts → E2E. Dịch en là thứ U05 đang chờ (`HELP-ANCHOR-EN`), nên làm sớm.
- Đổi tên tệp en (Q-U06-01) trong T-U06-11.
- Không dữ liệu người dùng; `settings.ui.guide_width` mặc định 400.

## 6. Rủi ro
- Hiệu năng `{@html}` trang dài (bài 03 ~ 10 KB) — không đáng kể; ảnh lazy.
- Worker trong Tauri/WebView2: CSP hiện tại không có `worker-src`, trình duyệt dùng `script-src 'self'`, nên worker do Vite đóng gói cùng origin chạy được; kiểm sớm ở T-U06-04, không nới CSP.
- Ánh xạ vị trí tô sáng fold ↔ gốc với ký tự tổ hợp — test bằng bảng fixture (repo không có fast-check).
