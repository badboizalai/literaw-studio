---
id: VER-U06
spec: SPEC-U06
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U06

> Skeleton — điền khi các task Done.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-U06-01 | REQ-U06-01, -02 | TC-UNIT-GUIDE-001, TC-E2E-016 | Một phần (T-U06-01, -02, -03) | TC-UNIT-GUIDE-001: 15/15 xanh (`pnpm -C tools/guide-build test`); `pnpm build` có `dist/guide/vi/toc.json`, `search-index.json` (T-U06-03), build 2 lần cùng byte; lint E (T-U06-02). Còn: TC-E2E-016 T-U06-12: TC-E2E-016 trong `e2e/help/guide.spec.ts` (mọi test chặn mạng và đòi 0 yêu cầu ra ngoài); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |
| AC-U06-02 | REQ-U06-03, -19 | TC-UNIT-GUIDE-002 | Đạt (T-U06-02) | TC-UNIT-GUIDE-002: 3/3 xanh (`pnpm -C tools/guide-build test`): 5 lỗi AC-U06-02 đúng mã + `file:line`, kiểm schema front-matter/tên tệp/trùng `order`, link nội bộ + dự phòng en→vi, link ngoài, HTML thô, ảnh > 200 KB. T-U06-11: `pnpm guide:lint --report` trên nội dung thật giảm từ 19 lỗi thiếu anchor xuống 0 lỗi. |
| AC-U06-03 | REQ-U06-04 | TC-E2E-004, TC-E2E-GUIDE-001, TC-PERF-GUIDE-001 | Một phần (T-U06-05) | Chromium trên bản build: F1 đưa focus tới heading; phát sự kiện cho 38/38 anchor tooltip vi phân biệt, đều mở đúng heading và focus. Còn đo ngân sách thời gian. T-U06-12: TC-E2E-GUIDE-001 (mọi anchor vi và en), TC-PERF-GUIDE-001 (`guide-perf.spec.ts`: lần đầu ≤ 300 ms, đã tải ≤ 100 ms, heap ≤ 25 MB); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |
| AC-U06-04 | REQ-U06-05, -06 | TC-UNIT-GUIDE-003, TC-E2E-GUIDE-002 | Một phần (T-U06-05) | TC-UNIT-GUIDE-003: thiếu tệp/anchor en dùng bản vi với nhãn và `lang="vi"`; thiếu cả hai mở trang chủ và ghi cảnh báo; có kiểm nhãn trạng thái bản nháp trong dữ liệu. Còn TC-E2E-GUIDE-002. T-U06-12: TC-E2E-GUIDE-002 (bỏ trang 06 khỏi toc en, anchor hỏng); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |
| AC-U06-05 | REQ-U06-07 | TC-UNIT-UI-005, TC-UNIT-GUIDE-004 | Đạt (T-U06-03, -04) | TC-UNIT-UI-005, TC-UNIT-GUIDE-004: 8/8 xanh (tổng 30/30 `pnpm -C tools/guide-build test`); dùng chung `fold()` (`ui/src/lib/text/fold.ts`); 35 truy vấn golden `vi` + 14 `en` đạt top-3; `vi/search-index.json` 69 KB, `en/search-index.json` 29 KB. T-U06-04: TC-UNIT-GUIDE-004 8/8 xanh ở UI, gồm lọc cụm theo thân bài, tô sáng NFC/NFD/`đ` sau ký tự ngoài BMP, nạp lười theo locale, thử lại khi lỗi và giới hạn 20 kết quả. |
| AC-U06-06 | REQ-U06-08, -09 | TC-PERF-GUIDE-002, TC-E2E-GUIDE-003 | Một phần (T-U06-04, T-U06-06) | TC-PERF-GUIDE-002: Vitest bench trên 47 mục thực, p99 nạp JSON 1,72 ms và tìm tiền tố 3,71 ms. Chromium chạy bundle Vite dưới CSP hiện tại với 47 mục thực và 3 mục kiểm thử, 280 tiền tố, p95 2,6 ms, truy vấn đầu 17,9 ms, 0 long task và 0 vi phạm CSP. Còn đo trên Tier C và TC-E2E-GUIDE-003 ở T-U06-12. T-U06-06: TC-E2E-GUIDE-003 bản component (`ui/tests/guide/searchUi.test.ts`, 3 test: debounce, `<mark>`, ↑/↓/Enter/Esc, `/` và Ctrl+F, aria-live "5 kết quả", đổi locale) đạt trên Vitest/jsdom, searchGuide giả lập. T-U06-12: TC-E2E-GUIDE-003 và TC-PERF-GUIDE-002 trong trình duyệt (≤ 100 ms sau debounce, 0 long task); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). Tier C và NVDA: thủ công, chưa làm. |
| AC-U06-07 | REQ-U06-10 | TC-E2E-GUIDE-004 | Một phần (T-U06-07) | TC-E2E-GUIDE-004 bản component xanh (`ui/tests/guide/localeSwitch.test.ts`: cùng anchor, giữ tỉ lệ trong mục, Quay lại; layout giả lập trên jsdom). Truy vấn chạy lại khi đổi locale: `searchUi.test.ts`. Còn E2E trong trình duyệt thật ở T-U06-12. T-U06-12: TC-E2E-GUIDE-004 ở `#can-bang-trang`; đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). Còn mở: ở `#tong` thẻ công thức được chèn sau khi khôi phục vị trí nên có thể lệch quá 1 dòng (suy từ mã, chưa đo; `test.fixme`). |
| AC-U06-08 | REQ-U06-11, -12 | TC-UNIT-GUIDE-005, TC-E2E-GUIDE-005 | Một phần (T-U06-05) | TC-UNIT-GUIDE-005: lịch sử giới hạn 50 mục, điều hướng bằng Alt+←/→, Esc trả focus, chặn phím đơn, kẹp và lưu độ rộng qua store giả lập. Chromium: kéo từ 400 tới 700 px kẹp ở 640 px, tải lại giữ 640 px qua IPC giả lập. 1920×768 ghép cạnh (vùng làm việc 920 px), 1366×768 phủ panel inert (vùng làm việc giữ 766 px). Còn TC-E2E-GUIDE-005. T-U06-12: TC-E2E-GUIDE-005 (1920 và 1366×768, nhớ độ rộng, Alt+←, Esc, phím `1`); dùng slider `edit.detail` vì panel Phơi sáng chưa có trong app; đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |
| AC-U06-09 | REQ-U06-13, -14 | TC-UNIT-GUIDE-006, TC-E2E-GUIDE-006 | Một phần (T-U06-08) | TC-UNIT-GUIDE-006 xanh (`ui/tests/guide/try.test.ts`, vitest toàn bộ 616/616): nút an toàn, lint `GUIDE-TRY`, lý do `aria-disabled`, focus control Đường cong ở 1366 và 1920 px (jsdom). Còn TC-E2E-GUIDE-006. T-U06-12: TC-E2E-GUIDE-006; đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |
| AC-U06-10 | REQ-U06-15, -16, -17 | TC-UNIT-GUIDE-007, TC-E2E-GUIDE-007 | Một phần (T-U06-09) | TC-UNIT-GUIDE-007 xanh (`ui/tests/guide/recipe.test.ts`, vitest toàn bộ 621/621): lint `GUIDE-RECIPE`, "Phơi sáng +0,30 EV", đúng 1 `dev_set_params` với `label` là key i18n, Hoàn tác gọi `dev_undo`, vô hiệu kèm lý do (IPC giả lập). Còn TC-E2E-GUIDE-007 (History thật, `Ctrl+Z`). T-U06-12: TC-E2E-GUIDE-007 với IPC giả lập (1 `dev_set_params`, Hoàn tác trên toast); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). Chưa kiểm: slider đổi giá trị, History thật và `Ctrl+Z` (`edit.undo` chưa đăng ký ở AppShell; `test.fixme`). |
| AC-U06-11 | REQ-U06-18, -22 | TC-E2E-GUIDE-008, TC-E2E-021 | Một phần (T-U06-12) | TC-E2E-GUIDE-008 đạt trên Chromium cục bộ: 6 trang có bảng HTML ở mỗi ngôn ngữ, có tiêu đề cột, axe và không cuộn ngang ở ngăn 400 px. TC-E2E-021 đạt cho 5 module ở vi/en. Bảng cài đặt xuất ảnh ở `10-xu-ly-hang-loat-va-xuat-anh#xuat-anh` hiện được render thành văn bản trong danh sách đánh số. Guide chưa có ảnh nên CLS do ảnh không kiểm được. NVDA, zoom 200 %: thủ công, chưa làm. |
| AC-U06-12 | REQ-U06-20, -21 | TC-UNIT-GUIDE-008 | Đạt (T-U06-13) | `pnpm -C tools/guide-build test` đạt 30/30, gồm các ca về ngưỡng S8, dung lượng, báo cáo và CLI. Sau khi bổ sung mục en `#xem-lai-huong-dan-nhanh`, `pnpm guide:lint --sprint S8 --report` trả mã 0 với 0 lỗi, 0 cảnh báo. Xem §3. |
| AC-U06-13 | REQ-U06-23 | TC-UNIT-GUIDE-009 | Đạt (T-U06-10) | TC-UNIT-GUIDE-009 xanh (`ui/tests/guide/shortcuts.test.ts`, 5/5; `pnpm -C tools/guide-build test` 30/30; `ui/tests/guide/` 35/35): render an toàn `[[shortcuts:<scope>]]`, lint `GUIDE-SHORTCUT-SCOPE` kèm `file:line`, bảng sống `<th scope="col|row">` + `<kbd>` cập nhật theo `applyOverrides` và đổi locale (cả trực tiếp và qua `AppShell`), `vi/11-phim-tat.md` dùng `[[shortcuts:global|library|edit]]`; `pnpm guide:lint` 0 lỗi, `pnpm lint` và `pnpm i18n:check` sạch. |
| AC-U06-14 | REQ-U06-24 | TC-UNIT-GUIDE-010 | Đạt (T-U06-05) | TC-UNIT-GUIDE-010 xanh; `pnpm lint` và `pnpm i18n:check` 0 lỗi. Đã sinh lại bảng tooltip và kiểu key từ vi/en. |
| AC-U06-15 | REQ-U06-25 | TC-UNIT-GUIDE-003, TC-E2E-004 | Một phần (T-U06-05) | TC-UNIT-GUIDE-003 và kiểm nhanh Chromium: F1 ở body mở bài Thư viện; hai lần F1 ở control mở L2 rồi đúng anchor của control. Còn TC-E2E-004. T-U06-12: TC-E2E-004 (F1 module, F1 hai lần, menu, tìm không dấu, en, mục lục); đạt trên Chromium cục bộ (`pnpm e2e`, 35 đạt, 5 bỏ qua). |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-GUIDE-001…010, TC-E2E-GUIDE-001…008, TC-PERF-GUIDE-001…002.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Mở guide lần đầu → anchor p95 | ≤ 300 ms | | Tier B | |
| Trang đã tải p95 | ≤ 100 ms | | Tier B | |
| Tìm kiếm p95 | ≤ 100 ms | 2,6 ms (280 lượt, 50 mục) | Chromium headless trên Linux | Đạt khi đo cục bộ, chờ Tier C |
| Nạp chỉ mục lười (gồm truy vấn đầu) | ≤ 150 ms | 17,9 ms | Chromium headless trên Linux | Đạt khi đo cục bộ, chờ Tier C |
| `search-index.json` | ≤ 1 MB/locale | 86,7 KB (vi) / 88,6 KB (en) | WSL, build T-U06-13 | Đạt |
| Tổng guide | ≤ 15 MB | 281,7 KB | WSL, build T-U06-13 | Đạt |

## 3. Nội dung
| Chỉ số | Mục tiêu S8 | Thực đo |
|---|---|---|
| Số bài vi (H2) | ≥ 40 | 63 |
| Anchor tooltip trỏ bài ≥ 200 ký tự | ≥ 90 % | 352/386 (91,2 %) |
| Parity en (mọi tệp và anchor) | 100 % | Tệp 14/14 (100 %); anchor 65/65 (100 %) |

## 4. i18n / A11y / Bảo mật
- [ ] `common.guide.*` vi/en  - [ ] NVDA, zoom 200 %, axe  - [ ] HTML allowlist, CSP, không link ngoài  - [ ] offline

## 5. Hiến chương
- [ ] Điều 1, 2, 3.4, 5, 6.2, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U06-06 (CHG-0066), T-U06-13: chạy lại bộ help E2E trên Chromium headless/Linux với viewport mặc định 1366×768 (các ca có viewport riêng giữ kích thước gốc), 29 đạt, 5 bỏ qua. TC-E2E-GUIDE-005 xác nhận ngăn phủ panel phải (`inert`), Alt+←, chặn phím đơn và Esc trả focus. Đo bổ sung bằng Playwright ở trang Giới thiệu: ngăn 400×600 px (x=966, y=48), vùng làm việc rộng 766 px (ngưỡng ≥ 480 px). Chênh lệch `scrollWidth − clientWidth` của trang, ngăn và vùng đọc đều 0 px. Sáu điều khiển nằm trọn trong vùng hiển thị: Quay lại, Tiến, Đóng, ô tìm kiếm, tay nắm đổi độ rộng và Mục lục (cuộn Mục lục vào vùng đọc, Playwright xác nhận có thể bấm). Phiên chính phụ trách ký duyệt bố cục dựa trên số đo này.
- Review Opus chưa được ghi nhận. Các khoảng trống E2E và đo trên máy chuẩn ghi ở từng AC.
- Đầu vào T-U06-11 (`pnpm guide:build` trên bộ guide thật, 18 lỗi `GUIDE-ANCHOR-MISSING`, không có lỗi loại khác; `file:dòng`):
  - `vi/`: 00:33, 01:29, 01:34, 02:28, 03:20 (H3), 03:64 (H3), 03:79, 04:38, 05:35, 05:39, 06:44, 08:27, 08:32, 10:33
  - `en/`: 01-quick-start:28, 01-quick-start:33, 03:18 (H3), 03:49 (H3)

## 7. Ký duyệt
QA: ___  UX Lead: ___  Tech Lead: ___
