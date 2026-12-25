# Pipeline build guide — SPEC-U06

## 1. Lệnh
- `pnpm guide:build` → `tools/guide-build/` (package riêng trong `pnpm-workspace.yaml`, Node 22 chạy thẳng `.ts` như `tools/i18n-check`). Đầu ra `ui/public/guide/**` (gitignore; cùng đầu vào → cùng byte).
- `guidePlugin()` trong `ui/vite.config.ts` gọi cùng hàm build ở `buildStart` (mẫu: `i18nPlugin()`), nên `vite dev`, `vite build`, `tauri build` và E2E đều có guide mà không cần bước riêng. Bỏ qua khi chạy Vitest.
- `pnpm guide:lint [--report] [--sprint S8]` → rule `guide-lint-rules.md`.

## 2. Đầu vào
`docs/05-ux/user-guide/<locale>/NN-ten.md`, `docs/05-ux/user-guide/recipes/*.json`, `docs/05-ux/user-guide/media/*.webp`, `ui/src/lib/develop/catalog/manifest.develop.json` (U03), catalog `ui/tests/fixtures/param_catalog.{raw,rgb}.json` (sinh bởi `gen-contracts`, đúng dữ liệu `dev_param_catalog` trả về). Front-matter là các dòng `key: value` phẳng và mảng một dòng `[a, b]`: đọc bằng parser nhỏ, không thêm thư viện YAML.

## 3. Render (markdown-it)
| Thành phần | Cấu hình |
|---|---|
| Lõi | `markdown-it` CommonMark, `html:false`, `linkify:false`, `typographer:false` |
| Anchor | `{#id}` cuối heading → `id="id"`; heading không anchor ở H2/H3 → lỗi lint (không tự slug) |
| Link | `validateLink`: chỉ `guide:`, `#…`, `NN-ten.md#…` (viết lại thành `guide://NN-ten#…`; trình xem chặn click và gọi `GuideNav.open`); khác → lỗi |
| Ảnh | `media/x.webp` → `<img src="/guide/media/x.webp" alt width height loading="lazy">` (kích thước đọc bằng `readWebp` của `tools/i18n-check/src/rules/help/mediaWebp.ts`) |
| `[[try:<key>]]` | → `<button type="button" data-guide-try="<key>">` (nhãn chèn lúc chạy bằng `t('common.guide.try')` + nhãn tool) |
| `[[shortcuts:<scope>]]` | → `<div data-guide-shortcuts="<scope>"></div>` (render lúc chạy, REQ-U06-23) |
| Công thức | Blockquote kết thúc bằng `{recipe=<id>}` → `<section data-guide-recipe="<id>">` + văn bản gốc giữ làm mô tả; blockquote không có `{recipe=…}` là trích dẫn thường |
| Bảng | `<table>` + `<th scope="col">` |
| Hậu kiểm | Quét đầu ra bằng allowlist thẻ/thuộc tính (`h1-h3,p,ul,ol,li,strong,em,code,pre,blockquote,table,thead,tbody,tr,th,td,a[href],img[src,alt,width,height,loading],button[type,data-guide-try],div[data-guide-shortcuts],section[data-guide-recipe],mark,br,hr`); phát hiện ngoài allowlist → build fail |

## 4. Chỉ mục (MiniSearch)
- Tài liệu = mục H2/H3 (`GuideSearchDoc`); văn bản thuần từ token markdown-it.
- `processTerm = (t) => fold(t)` với `fold` import từ `ui/src/lib/text/fold.ts` (U01, đã merge; không chép); tách từ `/[\p{L}\p{N}]+/gu`; bỏ stop-word ngắn theo locale (`la, va, cua, cho, the, a, an, of, to`).
- `searchOptions`: `boost {title:3, keywords:2, body:1}`, `prefix:true`, `fuzzy: term.length >= 5 ? 1 : 0`, `combineWith:'AND'` (fallback `OR` nếu 0 kết quả). Cụm trong ngoặc kép: lọc hậu kỳ bằng `fold(body).includes(fold(phrase))`.
- Lưu `storeFields: ['title','pageTitle','snippetSrc']`; tuần tự hóa `JSON.stringify(miniSearch)`; nạp lại bằng `MiniSearch.loadJSON` lười trong Web Worker (`guideSearch.worker.ts`).
- Ánh xạ tô sáng: tạo bảng vị trí fold → vị trí gốc khi fold từng ký tự (NFD có thể tách 1 → n code unit).

## 5. Golden truy vấn (TC-UNIT-GUIDE-004)
`tools/guide-build/tests/queries.vi.json`: ≥ 30 cặp (truy vấn, anchor kỳ vọng trong top-3), gồm có dấu/không dấu/hoa/tiền tố/sai 1 ký tự/cụm; tương tự `queries.en.json` ≥ 10.

## 6. Ánh xạ F1 theo module (REQ-U06-25)
| Module | Anchor |
|---|---|
| library | `02-thu-vien-va-chon-anh#thu-vien` |
| edit | `03-chinh-sua-co-ban#che-do-su-dung` |
| retouch | `06-retouch-da#lam-min-da` |
| effects | `08-hieu-ung-anh-sang-film#hieu-ung` |
| export | `10-xu-ly-hang-loat-va-xuat-anh#xuat-anh` |
| (trang chủ: menu, anchor không tồn tại) | `00-gioi-thieu#ve-app` |
Dữ liệu này nằm trong `ui/src/lib/guide/moduleAnchors.ts` và được lint kiểm tồn tại.
