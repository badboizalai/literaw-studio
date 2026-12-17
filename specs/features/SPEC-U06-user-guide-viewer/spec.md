---
id: SPEC-U06
title: Sổ hướng dẫn tích hợp — trình xem Markdown vi/en offline, tìm kiếm không dấu, deep link từ tooltip, "Dùng thử" và công thức
status: Draft
version: 0.1
owner: Frontend/UX Engineer (A, R) · UX Lead/Technical Writer (R — nội dung) · i18n Translator (C) · QA (C)
refs:
  fr: [FR-166, FR-167, FR-170, FR-171, FR-156, FR-157]
  us: [US-095, US-096, US-097, US-089]
  nfr: [NFR-044, NFR-046, NFR-051, NFR-052, NFR-054, NFR-056, NFR-057, NFR-058]
  adr: [ADR-003]
---
# SPEC-U06 — Sổ hướng dẫn tích hợp (guide viewer)

> Nguồn: `docs/05-ux/06_USER_GUIDE_STRUCTURE.md` (cấu trúc tệp, front-matter, `{#anchor}`, tìm kiếm, `guide://`, `[[try:…]]`, công thức, "Chưa dịch", AC-GD-01…05), nội dung `docs/05-ux/user-guide/{vi,en}/*.md`, `03_TOOLTIP_SYSTEM_SPEC.md` §1 tầng 3. Hiến chương Điều 1, 5, 6.2, 11, 12.1. Nền tảng: SPEC-F05 (`t()`, sự kiện `help:open-guide`, rule `I18N-ANCHOR`), SPEC-U01 (shell, `PanelRegistry`, `ShortcutRegistry`, `fold()` trong `ui/src/lib/text/fold.ts`), SPEC-U05 (phủ anchor, `help-keys.json`), SPEC-P02 (`dev_param_catalog`, `dev_set_params`). Quyết định áp dụng: DEC-007, DEC-011, DEC-041.

## 1. Bối cảnh & mục tiêu
Người mới học bằng cách đọc ngay trong ứng dụng, kể cả khi không có Internet (US-095), và cần nhảy từ tooltip tới đúng bài (FR-167). Nội dung hiện có 13 tệp vi (~50 mục H2 có anchor) và 1 tệp en khác tên/anchor. Spec này định nghĩa: (1) **pipeline build** biên dịch Markdown → HTML an toàn + chỉ mục tìm kiếm cho từng locale (không parse Markdown lúc chạy); (2) **trình xem** dạng ngăn kéo cạnh ảnh để vừa đọc vừa làm; (3) **tìm kiếm không dấu** tiếng Việt < 100 ms; (4) liên kết sâu `guide://` từ tooltip, F1 và menu; (5) nút **Dùng thử** (nhảy tới control) và **Áp dụng công thức** (1 bước History, hoàn tác được); (6) lint nội dung guide trong CI.

## 2. Phạm vi
- Trong phạm vi:
  - Pipeline `pnpm guide:build`: đọc `docs/05-ux/user-guide/<locale>/*.md` → `ui/static/guide/<locale>/{toc.json, pages/<file>.html, search-index.json}` + `guide/media/*.webp`; markdown-it (CommonMark, `html:false`) + plugin anchor `{#id}`, `[[try:key]]`, `[[shortcuts:scope]]`, khối công thức, ảnh, link nội bộ.
  - Chỉ mục MiniSearch tuần tự hóa lúc build, đơn vị tìm = mục H2 (và H3), trường `title`, `keywords`, `body`; chuẩn hóa `fold()` (NFC → NFD, bỏ dấu kết hợp, `đ/Đ→d`, chữ thường) dùng chung với U01.
  - Trình xem `GuideDrawer`: ngăn kéo phải (thay panel phải, đổi kích thước, không modal), mục lục, ô tìm kiếm, kết quả có đoạn trích + tô sáng, lịch sử Quay lại/Tiến, liên kết nội bộ, cuộn tới anchor, giữ vị trí khi đổi ngôn ngữ, nhãn "Chưa dịch".
  - Mở guide: menu Trợ giúp → Sổ hướng dẫn, `F1` khi không có control focus (trang chủ hoặc bài theo module hiện tại), sự kiện `help:open-guide{anchor, sourceKey}` (U05/F05), link `guide://` trong ứng dụng (U07, thông báo lỗi).
  - "Dùng thử" `[[try:<toolKey>]]`: chuyển module/panel, hiện control (tạm nâng tầng UI nếu cần, có thông báo), focus + làm nổi bật.
  - Công thức: khối `> **Công thức:** …` tham chiếu `{recipe=<id>}` → `docs/05-ux/user-guide/recipes/<id>.json` (JsonMergePatch tham số + nhãn); nút "Áp dụng" → `dev_set_params` 1 bước History.
  - `[[shortcuts:<scope>]]` render bảng phím tắt sống từ `ShortcutRegistry` (tránh lệch với bài 11).
  - Lint guide trong CI (`pnpm guide:lint`): front-matter, anchor tường minh/duy nhất, link/ảnh/alt, `try`/`recipe` hợp lệ, parity vi/en, số bài ≥ 40.
- **Ngoài phạm vi (Out of scope):**
  - Viết nội dung bài (UX Lead/Technical Writer theo `06_USER_GUIDE_STRUCTURE.md`); dịch en đầy đủ (i18n-translator, theo ngưỡng §5).
  - Ctrl+K tìm lệnh/tool (FR-170, v1) — spec chỉ cung cấp API `searchGuide()` tái sử dụng; từ điển thuật ngữ hover (FR-169, v1).
  - Bảng phím tắt độc lập (U01 T-U01-11); tooltip (F05/U05); tour (U07).
  - Video, cập nhật guide qua mạng, guide cửa sổ rời (pop-out, v1.x).
  - IPC `guide_index`/`guide_get_page`/`guide_search` (05_API_CONTRACTS §11) — không dùng, tài sản tĩnh đóng gói trong UI (Q-U06-04).

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-U06-01 | Ubiquitous | Nội dung guide SHALL được biên dịch lúc build thành HTML tĩnh đã làm sạch và chỉ mục tìm kiếm cho từng locale, đóng gói trong ứng dụng; lúc chạy SHALL không parse Markdown, không tải mạng. | NFR-046, AC-GD-04, Điều 1 |
| REQ-U06-02 | Ubiquitous | Renderer SHALL tắt HTML thô (`html:false`), chỉ cho phép giao thức link `guide:`, `#`, đường dẫn tương đối tới tệp guide, và `try:`/`recipe:` nội bộ; link ngoài (`http(s)`) SHALL bị lint chặn; HTML sinh ra SHALL không chứa `<script>`, thuộc tính `on*`, `style` nội tuyến, và SHALL hiển thị được dưới CSP của F04 (`script-src 'self'`). | NFR-044, Điều 1 |
| REQ-U06-03 | Ubiquitous | Mỗi heading H2/H3 SHALL có anchor tường minh `{#id}` duy nhất trong tệp; mỗi tệp SHALL có front-matter `title`, `order`, `keywords`, `locale_status ∈ {done, draft}` (tùy chọn, mặc định `done`). | 06_UGS §1, AC-GD-02 |
| REQ-U06-04 | Event | WHEN nhận `help:open-guide{anchor}` hoặc kích hoạt link `guide://<file>#<anchor>`, hệ thống SHALL mở ngăn guide (nếu đang đóng), tải trang `<file>` của locale hiện tại và cuộn tới heading `<anchor>` với heading ở đầu vùng nhìn và được focus (tabindex −1) trong ≤ 300 ms (lần đầu) / ≤ 100 ms (trang đã tải). | FR-167, AC-GD-02 |
| REQ-U06-05 | If…then | IF tệp hoặc anchor không tồn tại ở locale hiện tại, THEN hệ thống SHALL mở bản vi tương ứng kèm nhãn `common.guide.untranslated`; IF không tồn tại ở cả vi, THEN SHALL mở trang chủ guide kèm thông báo `common.guide.not_found` và ghi log `warn`. | AC-GD-04, Điều 12.1 |
| REQ-U06-06 | State | WHILE trang của locale hiện tại có `locale_status: draft` hoặc là bản dự phòng vi, trình xem SHALL hiển thị nhãn "Chưa dịch"/"Bản nháp" ở đầu trang. | 06_UGS §2 |
| REQ-U06-07 | Ubiquitous | Tìm kiếm SHALL không phân biệt dấu và hoa thường bằng `fold()` chung (NFD, bỏ dấu kết hợp, `đ→d`) áp cho cả chỉ mục lẫn truy vấn; SHALL hỗ trợ tiền tố, cụm từ trong ngoặc kép, và sai 1 ký tự với từ ≥ 5 ký tự; xếp hạng ưu tiên `title` (×3) > `keywords` (×2) > `body`. | AC-GD-01, FR-170, TC-UNIT-UI-005 |
| REQ-U06-08 | Event | WHEN người dùng gõ vào ô tìm kiếm, hệ thống SHALL trả kết quả (tối đa 20 mục: tiêu đề mục, tên bài, đoạn trích ≤ 160 ký tự có tô sáng theo vị trí đã fold) trong ≤ 100 ms p95 sau khi debounce 80 ms, trên luồng không chặn nhập. | FR-170, NFR-054 |
| REQ-U06-09 | Ubiquitous | Kết quả tìm kiếm SHALL điều hướng được bằng bàn phím (`↓/↑`, `Enter`, `Esc`), theo mẫu ARIA combobox/listbox, và số kết quả SHALL được thông báo qua `aria-live` (`common.guide.result_count`). | NFR-051 |
| REQ-U06-10 | Event | WHEN người dùng đổi ngôn ngữ UI khi guide đang mở, trình xem SHALL hiển thị cùng tệp và cùng anchor gần nhất phía trên vùng nhìn ở locale mới (bù độ lệch theo tỉ lệ trong mục), giữ lịch sử điều hướng, và đổi chỉ mục tìm kiếm (truy vấn đang có SHALL chạy lại). | AC-GD-03, FR-156 |
| REQ-U06-11 | Ubiquitous | Trình xem SHALL cung cấp mục lục (theo `order`, H1 → H2), Quay lại/Tiến (`Alt+←/→`, nút), lịch sử ≤ 50 mục trong phiên, liên kết nội bộ giữa bài, và nút đóng (`Esc` khi focus trong ngăn, trả focus về phần tử đã mở guide). | 06_UGS §1 |
| REQ-U06-12 | Ubiquitous | Ngăn guide SHALL không modal: ảnh và panel còn lại vẫn thao tác được; độ rộng 320–640 px (mặc định 400), nhớ trong `settings.ui`; ở cửa sổ < 1280 px ngăn SHALL phủ lên panel phải thay vì thu nhỏ canvas dưới 50 %. | NFR-058, 01_UX §5 |
| REQ-U06-13 | Event | WHEN người dùng bấm nút "Dùng thử" do `[[try:<toolKey>]]` sinh ra, hệ thống SHALL chuyển tới module chứa control (qua `PanelRegistry`), mở panel, nếu control ẩn ở tầng UI hiện tại thì tạm hiện panel đó kèm thông báo `common.guide.try_revealed` (không đổi `settings.ui.level`), focus control và làm nổi bật 2 s (giảm chuyển động: viền tĩnh). | 06_UGS §1, FR-167 |
| REQ-U06-14 | If…then | IF control của `[[try:…]]` không khả dụng (cần ảnh đang mở, module chưa có, control bị khóa), THEN nút SHALL bị vô hiệu với tooltip lý do (`disabledReasonKey`) và SHALL không điều hướng. | TT-06 |
| REQ-U06-15 | Event | WHEN người dùng bấm "Áp dụng" trên thẻ công thức khi có ảnh đang mở, hệ thống SHALL gửi một `dev_set_params{patch: recipe.patch, label: t(recipe.labelKey)}` tạo đúng 1 bước History hoàn tác được bằng `Ctrl+Z`, và hiển thị toast xác nhận có nút Hoàn tác. | AC-GD-05, FR-150 |
| REQ-U06-16 | If…then | IF chưa có ảnh mở hoặc công thức chứa path không có trong `dev_param_catalog` của loại nguồn hiện tại, THEN nút "Áp dụng" SHALL bị vô hiệu với lý do, và công thức SHALL vẫn hiển thị thông số dạng chữ. | Điều 12.1 |
| REQ-U06-17 | Ubiquitous | Công thức SHALL được khai báo ở `recipes/<id>.json` (schema `contracts/guide-recipe.schema.json`) với `patch` chỉ chứa path tồn tại trong catalog và giá trị trong [min, max]; phần hiển thị thông số SHALL được sinh từ `patch` + `ParamMeta` (nhãn, đơn vị, định dạng `Intl`) thay vì chép tay. | DEC-012, REQ-U03-01 |
| REQ-U06-18 | Ubiquitous | Mọi ảnh trong guide SHALL nằm ở `guide/media/*.webp` (≤ 200 KB/ảnh), có alt không rỗng ở locale của trang; ảnh SHALL có kích thước khai báo để không dịch bố cục. | 06_UGS §2, NFR-051 |
| REQ-U06-19 | Ubiquitous | CI SHALL chạy `pnpm guide:lint` (`contracts/guide-lint-rules.md`); lỗi E (front-matter, anchor trùng/thiếu, link nội bộ gãy, ảnh thiếu/thiếu alt, `try` key không có trong `help-keys.json`, recipe không hợp lệ, link ngoài, HTML thô) SHALL fail PR. | AC-GD-02, NFR-056 |
| REQ-U06-20 | Ubiquitous | Bộ guide vi SHALL có ≥ 40 "bài" (mục H2 có anchor) và mỗi bài có `keywords` hoặc tiêu đề tìm được bằng truy vấn không dấu; ≥ 90 % tool-leaf có `guide_anchor` trỏ vào bài có nội dung ≥ 200 ký tự. | FR-166, NFR-056, US-095 |
| REQ-U06-21 | Ubiquitous | Bộ guide en SHALL dùng cùng tên tệp và cùng anchor với vi; tệp en thiếu SHALL dùng dự phòng vi (REQ-U06-05); lint parity SHALL ở mức cảnh báo đến string freeze S8 rồi thành lỗi cho tệp được đánh dấu bắt buộc. | REQ-U05-10, Q-F05-06 |
| REQ-U06-22 | Ubiquitous | Trình xem SHALL đạt WCAG 2.2 AA: cấu trúc heading đúng cấp, `lang` của trang theo locale nội dung (kể cả trang dự phòng vi trong UI en), tương phản ≥ 4,5:1, phóng chữ 200 % không mất nội dung, mọi chức năng dùng được bằng bàn phím, NVDA đọc được bảng và khối công thức. | NFR-051, NFR-052 |
| REQ-U06-23 | Event | WHEN `[[shortcuts:<scope>]]` được render, hệ thống SHALL dựng bảng từ `ShortcutRegistry.list(locale)` cho phạm vi đó lúc chạy (chord theo bố cục bàn phím hiện tại). | FR-171, REQ-U01-12 |
| REQ-U06-24 | Ubiquitous | Mọi chuỗi giao diện của trình xem SHALL qua `t()`; nội dung bài là dữ liệu Markdown theo locale (không phải key i18n) và SHALL không bị lint `no-literal-ui-string` áp dụng. | Điều 5, NFR-057 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-U06-01** (REQ-U06-01, -02) — Given `pnpm guide:build` trên bộ guide hiện có, When kiểm đầu ra, Then mỗi locale có `toc.json`, `search-index.json`, `pages/*.html`; quét HTML không có `<script`, `on[a-z]+=`, `style=`, `javascript:`; fixture Markdown chứa `<img onerror>` và `[x](javascript:alert(1))` → lint E và HTML không chứa phần tử/thuộc tính đó; E2E với mạng bị chặn mở/tìm được.
  - Kiểm chứng: TC-UNIT-GUIDE-001, TC-E2E-016
- **AC-U06-02** (REQ-U06-03, -19) — Given fixture có H2 thiếu `{#id}`, anchor trùng, link `[a](03-chinh-sua-co-ban.md#khong-co)`, ảnh thiếu alt, front-matter thiếu `order`, When `pnpm guide:lint`, Then 5 lỗi E đúng mã rule, có `file:line`.
  - Kiểm chứng: TC-UNIT-GUIDE-002
- **AC-U06-03** (REQ-U06-04) — Given guide đóng, When phát `help:open-guide{anchor:"03-chinh-sua-co-ban#tong"}`, Then ngăn mở, heading "Tông" ở đầu vùng nhìn và có focus trong ≤ 300 ms; lần thứ hai (đã tải) ≤ 100 ms; mọi `guide_anchor` trong locales mở đúng heading (lặp toàn bộ key).
  - Kiểm chứng: TC-E2E-004, TC-E2E-GUIDE-001, TC-PERF-GUIDE-001
- **AC-U06-04** (REQ-U06-05, -06) — Given UI en và tệp `06-retouch-da` chưa có bản en, When mở `06-retouch-da#lam-min-da`, Then hiển thị bản vi, `lang="vi"` trên vùng nội dung, nhãn "Not translated yet"; anchor không tồn tại ở cả hai → trang chủ + thông báo, không hộp lỗi.
  - Kiểm chứng: TC-UNIT-GUIDE-003, TC-E2E-GUIDE-002
- **AC-U06-05** (REQ-U06-07) — Given chỉ mục vi, When tìm "mau da", "MÀU DA", "màu da", "duong cong", "đường cong", "phoi sang", "phơi sán", Then 3 truy vấn đầu cùng kết quả đầu là mục màu da (06-retouch-da hoặc 04), "duong cong"/"đường cong" ra `#duong-cong` đứng đầu, "phơi sán" (tiền tố) ra mục Phơi sáng; "dd" không khớp "đ" sai; truy vấn `"vùng sáng"` (cụm) chỉ trả mục chứa cụm.
  - Kiểm chứng: TC-UNIT-UI-005, TC-UNIT-GUIDE-004
- **AC-U06-06** (REQ-U06-08, -09) — Given chỉ mục vi đầy đủ (≥ 50 mục) trên Tier C, When gõ từng ký tự "can bang trang", Then mỗi lần trả ≤ 100 ms p95 sau debounce, không long task > 50 ms trên luồng UI; `↓` `Enter` mở kết quả; `aria-live` đọc "5 kết quả".
  - Kiểm chứng: TC-PERF-GUIDE-002, TC-E2E-GUIDE-003
- **AC-U06-07** (REQ-U06-10) — Given đang đọc `03-chinh-sua-co-ban#tong` (cuộn giữa mục) ở vi, When đổi sang English, Then trang en (hoặc dự phòng vi) cùng anchor `#tong` hiển thị, độ lệch trong mục giữ theo tỉ lệ (± 1 dòng), Quay lại vẫn về trang trước đó; truy vấn tìm kiếm chạy lại với chỉ mục en.
  - Kiểm chứng: TC-E2E-GUIDE-004
- **AC-U06-08** (REQ-U06-11, -12) — Given guide mở từ nút menu, When `Alt+←` sau 2 lần điều hướng, `Esc`, Then về trang trước, đóng ngăn, focus trả về nút menu; kéo cạnh ngăn tới 700 px → kẹp 640; khởi động lại giữ độ rộng; trong khi guide mở, kéo slider Phơi sáng vẫn hoạt động.
  - Kiểm chứng: TC-UNIT-GUIDE-005, TC-E2E-GUIDE-005
- **AC-U06-09** (REQ-U06-13, -14) — Given tầng UI `basic` và bài có `[[try:edit.curve.point_curve]]` (control tier `advanced`), When bấm "Dùng thử", Then module Chỉnh sửa, panel Đường cong hiện tạm, thông báo `try_revealed`, control có focus và viền nổi bật 2 s; `settings.ui.level` vẫn `basic`; khi không có ảnh mở và control cần ảnh → nút vô hiệu với lý do.
  - Kiểm chứng: TC-UNIT-GUIDE-006, TC-E2E-GUIDE-006
- **AC-U06-10** (REQ-U06-15, -16, -17) — Given ảnh RAW đang mở và công thức `portrait_soft_bright` (patch 4 tham số), When bấm "Áp dụng", Then đúng 1 lời gọi `dev_set_params` có `label`, History +1, giá trị 4 slider đổi; `Ctrl+Z` khôi phục hết; công thức có path không tồn tại → nút vô hiệu, lint E; phần hiển thị thông số khớp `ParamMeta` (vd "Phơi sáng +0,30 EV").
  - Kiểm chứng: TC-UNIT-GUIDE-007, TC-E2E-GUIDE-007
- **AC-U06-11** (REQ-U06-18, -22) — Given trang có ảnh và bảng, When chạy axe + NVDA + zoom 200 %, Then 0 vi phạm nghiêm trọng, ảnh có alt, bảng đọc được tiêu đề cột, không cuộn ngang ở 400 px; CLS = 0 khi ảnh tải.
  - Kiểm chứng: TC-E2E-GUIDE-008, TC-E2E-021
- **AC-U06-12** (REQ-U06-20, -21) — Given bộ guide ở commit, When `pnpm guide:lint --report`, Then báo cáo số bài vi (≥ 40), % tool-leaf trỏ tới bài ≥ 200 ký tự (≥ 90 %), parity vi/en (tệp + anchor) — dưới ngưỡng sprint → fail.
  - Kiểm chứng: TC-UNIT-GUIDE-008
- **AC-U06-13** (REQ-U06-23) — Given bài `11-phim-tat` chứa `[[shortcuts:edit]]`, When đổi phím trong registry giả lập, Then bảng hiển thị phím mới, không cần build lại guide.
  - Kiểm chứng: TC-UNIT-GUIDE-009
- **AC-U06-14** (REQ-U06-24) — Given mã `ui/src/lib/guide/**`, When ESLint + `i18n:check`, Then 0 chuỗi cứng; mọi chuỗi giao diện có vi/en.
  - Kiểm chứng: TC-UNIT-GUIDE-010

## 5. Ngân sách phi chức năng
| Chỉ số | Mục tiêu | Cách đo | TC |
|---|---|---|---|
| Mở guide lần đầu tới anchor | ≤ 300 ms p95 Tier B (tải `toc` + trang + cuộn) | E2E timing | TC-PERF-GUIDE-001 |
| Mở trang đã tải | ≤ 100 ms p95 | E2E timing | TC-PERF-GUIDE-001 |
| Tìm kiếm mỗi truy vấn | ≤ 100 ms p95 Tier C sau debounce 80 ms; 0 long task > 50 ms | Vitest bench + PerformanceObserver | TC-PERF-GUIDE-002 |
| Nạp chỉ mục tìm kiếm | ≤ 150 ms, lười (lần đầu focus ô tìm/ mở guide) | mark | TC-PERF-GUIDE-002 |
| Kích thước | `search-index.json` ≤ 1 MB/locale (gzip trong gói); HTML + ảnh guide ≤ 15 MB tổng | build report | TC-UNIT-GUIDE-008 |
| Bộ nhớ khi mở | ≤ 25 MB heap JS tăng thêm | heap snapshot | TC-PERF-GUIDE-001 |
| `pnpm guide:build` + lint | ≤ 20 s CI | thời gian job | TC-UNIT-GUIDE-008 |
| Độ chính xác màu | Không áp dụng (ảnh minh họa sRGB) | — | — |

Ngưỡng nội dung theo sprint (REQ-U06-20/-21): S8 vi ≥ 40 bài, ≥ 90 % anchor tooltip có bài ≥ 200 ký tự; en: 100 % tệp `01`, `03`, `11`, `12` cùng tên/anchor, phần còn lại dự phòng vi được chấp nhận ở MVP (Q-U06-02).

## 6. UX, i18n, tooltip, hướng dẫn
- **Tool-leaf mới (4 trường):** `common.guide.search` (ô tìm), `common.guide.back`, `common.guide.forward`, `common.guide.close`, `common.guide.toc_toggle`, `common.guide.resize`, `common.guide.try` (nút Dùng thử), `common.guide.apply_recipe` (nút Áp dụng). Anchor đề xuất: `00-gioi-thieu#goi-y-va-tro-giup`.
- **Chuỗi thường mới:** `common.guide.untranslated` ("Chưa dịch — đang hiển thị bản tiếng Việt" / "Not translated yet — showing Vietnamese"), `common.guide.draft`, `common.guide.not_found`, `common.guide.result_count` (ICU plural `{count}`), `common.guide.try_revealed` (ICU `{panel}`), `common.guide.try_needs_image`, `common.guide.recipe_title`, `common.guide.recipe_applied` (ICU `{name}`), `common.guide.recipe_needs_image`, `common.guide.recipe_invalid`, `common.guide.home`, `common.guide.drawer_label` (aria). Nhãn công thức: `guide.recipe.<id>.name` (mới, module `guide`? — xem Q-U06-05; đề xuất `common.guide.recipe.<id>`).
- **Dùng lại:** `common.guide.{title,search_placeholder,no_results,toc}`, `common.menu.help.guide`, `common.button.{close,back}`, `common.toast.undo` (nếu có, nếu không dùng `common.button.undo`).
- **Phím:** `F1` (không có control focus) mở guide trang theo module; `Alt+←/→`; `Esc`; `/` hoặc `Ctrl+F` khi focus trong ngăn → ô tìm. Đăng ký qua `ShortcutRegistry` phạm vi `guide`.
- **A11y:** REQ-U06-09, -22; ngăn là `role="complementary"` có `aria-label`; tô sáng kết quả bằng `<mark>`.
- **Văn phong nội dung:** theo `06_USER_GUIDE_STRUCTURE.md` §2; công thức ghi "điểm xuất phát".

## 7. Dữ liệu & hợp đồng
- `contracts/guide_types.ts` — `GuideToc`, `GuidePageMeta`, `GuideSearchDoc`, `GuideSearchHit`, `GuideRecipe`, `GuideNav` (API trình xem), `searchGuide()`.
- `contracts/guide-build.md` — pipeline build, plugin markdown-it, quy tắc HTML an toàn, định dạng đầu ra, cấu hình MiniSearch.
- `contracts/guide-lint-rules.md` — rule `GUIDE-*`, mức, TC, ngưỡng.
- `contracts/guide-recipe.schema.json` — schema công thức.
- `contracts/guide-frontmatter.schema.json` — schema front-matter.
- IPC dùng: `dev_param_catalog`, `dev_set_params` (P02), `settings_get/settings_set` (`settings.ui.guide_width`). Không IPC mới.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** F05 (`help:open-guide`, `t()`), U01 (shell drawer slot, `PanelRegistry` tra `toolKey → panel`, `ShortcutRegistry`, `fold.ts` T-U01-11), U05 (`help-keys.json`, anchor vi/en đồng nhất), P02 (catalog + `dev_set_params`), nội dung từ UX Lead.
- **Rủi ro:** en guide khác tên/anchor với vi (hiện `01-quick-start#install` vs `01-bat-dau-nhanh#cai-dat`) → đổi tên en theo vi (Q-U06-01).
- **Rủi ro:** MiniSearch fuzzy trên tiếng Việt đã fold có thể khớp nhầm từ ngắn ("ma", "mau") → fuzzy chỉ cho từ ≥ 5 ký tự, golden truy vấn (`guide-build.md` §5).
- **Rủi ro:** công thức chép giá trị trend thiếu kiểm chứng (RISK-012) → ghi "điểm xuất phát", duyệt Trend Curator.
- **Rủi ro:** bảo mật — HTML build từ repo nhưng vẫn coi là không tin cậy (defense in depth, CSP).

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q-U06-01 — Đổi tên `user-guide/en/01-quick-start.md` → `01-bat-dau-nhanh.md` và anchor en dùng slug vi (`#cai-dat`) để khớp `guide_anchor` chung (Q-F05-06, REQ-U05-10)? Spec đề xuất có (anchor là ID, không phải chữ hiển thị); đề xuất DEC. — UX Lead + i18n — S6
- [ ] Q-U06-02 — FR-166 "≥ 40 bài": spec định nghĩa "bài" = mục H2 có anchor (hiện ~50). Nếu PM muốn 40 tệp riêng, phải tách tệp lớn. Đề xuất DEC. — PM — S6
- [ ] Q-U06-03 — Renderer: IMP-GUIDE-002 nêu marked + DOMPurify lúc chạy; `06_UGS` nêu markdown-it. Spec chọn markdown-it **lúc build** (`html:false`, không cần DOMPurify lúc chạy). Cần Tech Lead đồng ý; đề xuất DEC. — Tech Lead — S6
- [ ] Q-U06-04 — 05_API_CONTRACTS §11 có `guide_index`, `guide_get_page`, `guide_search` (Rust). Spec không dùng (tài sản tĩnh trong UI) → đề xuất xóa khỏi API (CHG). — Tech Lead — S6
- [ ] Q-U06-05 — Cú pháp công thức: `06_UGS` chỉ có `> **Công thức:** …` văn bản tự do, không máy đọc được. Spec thêm `{recipe=<id>}` + tệp JSON; tên công thức ở key i18n `common.guide.recipe.<id>` hay trường `name` trong JSON theo locale? Spec chọn key i18n. — UX Lead — S6
- [ ] Q-U06-06 — Chế độ ngăn kéo vs cửa sổ rời: FR-166 nói "Panel Help"; spec chọn ngăn kéo không modal thay panel phải. UX xác nhận bố cục ở 1366×768. — UX Lead — S6
- [ ] Q-U06-07 — `F1` khi không có control focus: mở trang chủ hay bài của module hiện tại? Spec chọn bài của module (bảng ánh xạ module → anchor trong `guide-build.md` §6). — UX Lead — S6
