---
id: VER-U03
spec: SPEC-U03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U03

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-U03-01 | REQ-U03-01, -02, -03 | TC-UNIT-DEVUI-001, TC-UNIT-DEVUI-002 | Xanh ở chế độ cảnh báo: TC-UNIT-DEVUI-001/002 (`vitest run tests/develop/coverage.test.ts` 7/7); lint literal (T-U03-04: 123/123). Tồn đọng: `/curve/{rgb,r,g,b}` chưa có trong catalog (§6) | `ui/tests/develop/coverage.test.ts`; `tools/eslint-plugin-literaw/tests/no-param-literal.test.ts` (PR #164) |
| AC-U03-02 | REQ-U03-01 | TC-UNIT-DEVUI-003 | Một phần: TC-UNIT-DEVUI-003 xanh ở mức factory; `aria-*`, nhãn và vạch neutral của component chờ T-U03-05. Catalog thật chưa có `kind`/`options` (§6) | `ui/tests/develop/factory.test.ts` |
| AC-U03-03 | REQ-U03-04, -05 | TC-UNIT-UI-002, TC-UNIT-DEVUI-004, TC-PERF-DEVUI-001 | Một phần: Unit xanh. Chromium giả lập IPC đo p95 14,3 ms (mục tiêu ≤ 4 ms), 0 long task > 50 ms | `ui/tests/develop/commit.test.ts`; `tools/bench/slider_latency/slider_latency.spec.ts` |
| AC-U03-04 | REQ-U03-05 | TC-PERF-DEVUI-002, TC-PERF-PIPE-002 | Chưa chạy WebView2 trên ảnh RAW 24 MP Tier A/B/C | `tools/bench/slider_latency/slider_latency.spec.ts` |
| AC-U03-05 | REQ-U03-06, -11 | TC-UNIT-UI-001, TC-UNIT-DEVUI-005 | Một phần: xanh (nhấp đúp/Delete/Backspace gửi `null`, chấm biến mất); `defaultRgb` và nhãn History thật chưa kiểm ở tầng này | `ui/tests/develop/slider.test.ts` |
| AC-U03-06 | REQ-U03-07 | TC-UNIT-UI-001, TC-UNIT-DEVUI-006 | Xanh (committer mock) | `ui/tests/develop/slider.test.ts` |
| AC-U03-07 | REQ-U03-08, -09 | TC-UNIT-DEVUI-007 | Xanh (parse, kẹp, định dạng, Enter/Esc/blur, `aria-live`) | `ui/tests/develop/numeric.test.ts`, `numericField.test.ts` |
| AC-U03-08 | REQ-U03-10 | TC-UNIT-DEVUI-008 | Xanh (jsdom; cuộn panel kiểm qua việc không `preventDefault`) | `ui/tests/develop/slider.test.ts` |
| AC-U03-09 | REQ-U03-12 | TC-UNIT-DEVUI-009 | Đạt: TC-UNIT-DEVUI-009 xanh (toàn lưới, 80 % = 12000 K, "5.500 K"/"5,500 K"); tiêu chí round-trip theo CHG-0042 | `ui/tests/develop/scales.test.ts`, `numeric.test.ts` |
| AC-U03-10 | REQ-U03-13 | TC-UNIT-DEVUI-010, TC-E2E-DEVUI-001 | Một phần: TC-UNIT-DEVUI-010 xanh. Chromium giả lập qua đặt lại section, hủy/xác nhận đặt lại tất cả và Ctrl+Z. Còn lưu sidecar với core thật | `ui/tests/develop/basicPanel.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-11 | REQ-U03-14, -15 | TC-UNIT-DEVUI-011, TC-UNIT-HIST-001 | Một phần (Vitest xanh trên mock kênh; `dev_get_histogram` chưa có ở core, chưa gắn vào panel/AppShell) | `ui/tests/develop/histogram.test.ts` |
| AC-U03-12 | REQ-U03-16, -17 | TC-UNIT-DEVUI-012, TC-E2E-DEVUI-002 | Một phần: TC-UNIT-DEVUI-012 qua vùng hover/kéo và readout trên mock. E2E bỏ qua do histogram chưa gắn vào Develop | `ui/tests/develop/histogramDrag.test.ts`, `ui/tests/develop/histogram.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-13 | REQ-U03-18, -19 | TC-UNIT-DEVUI-013, TC-UNIT-CRV-001 | Một phần: cả hai TC xanh (component, `curve_sample` và committer giả); TC-UNIT-DEVUI-013 xanh cho panel Đường cong + Color grading (`CurvePanel`, `GradingPanel`); chuột thật chưa kiểm trên trình duyệt | `ui/tests/develop/curve.test.ts`, `ui/tests/develop/curvePanel.test.ts` |
| AC-U03-14 | REQ-U03-20 | TC-UNIT-DEVUI-014, TC-E2E-DEVUI-003 | Một phần: unit và Chromium qua bàn phím/ARIA vi/en. Còn kiểm chứng NVDA | `ui/tests/develop/curve.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-15 | REQ-U03-21, -22 | TC-UNIT-DEVUI-015, TC-E2E-DEVUI-003 | Một phần: unit qua bánh xe. Chromium qua phím mũi tên và 3 slider ARIA. Còn kiểm chứng NVDA | `ui/tests/develop/wheel.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-16 | REQ-U03-23, -24 | TC-UNIT-DEVUI-016, TC-E2E-DEVUI-004 | Một phần: unit và Chromium qua chọn WB, toast vùng cháy, Esc và TAT với IPC giả lập. Còn ảnh G3 thật | `ui/tests/develop/tools.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-17 | REQ-U03-25, -26 | TC-UNIT-DEVUI-017, TC-E2E-DEVUI-005 | Một phần: unit và Chromium qua Auto/undo, chọn LUT hợp lệ và giữ LUT cũ khi lỗi. Còn kéo thả tệp trên Windows | `ui/tests/develop/basicPanel.test.ts`, `ui/tests/develop/profilePanel.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-18 | REQ-U03-27 | TC-UNIT-DEVUI-018, TC-E2E-DEVUI-006 | Một phần: unit và Chromium qua kéo góc 4:5 (±1 px ảnh), một patch khi thả và nắn đường thẳng −3,2° ± 0,1°. Windows chưa chạy | `ui/tests/develop/crop.test.ts`; `e2e/develop/develop.spec.ts` |
| AC-U03-19 | REQ-U03-28, -29 | TC-UNIT-DEVUI-019, TC-E2E-003, TC-E2E-021 | Một phần: TC-UNIT-DEVUI-019 xanh. Chromium advanced vi/en kiểm tra registry help, ARIA và axe (0 serious/critical). Còn đủ 3 chế độ và thứ tự Tab trên ứng dụng Windows | `ui/tests/develop/panels.test.ts`; `e2e/develop/layout-a11y.spec.ts` |
| AC-U03-20 | REQ-U03-30 | TC-UNIT-DEVUI-020, TC-UNIT-TIP-008 | Một phần: TC-UNIT-DEVUI-020 xanh (ẩn tooltip, phóng to nhãn); toast trong lúc kéo chưa kiểm | `ui/tests/develop/slider.test.ts` |
| AC-U03-21 | REQ-U03-31 | TC-UNIT-DEVUI-021, TC-PERF-DEVUI-003 | Đạt trên Chromium với IPC giả lập: 30 trường, 169 control, 100 lần, p95 2,8 ms, 0 patch ngược. Unit xanh | `ui/tests/develop/paramStore.test.ts`; `tools/bench/slider_latency/slider_latency.spec.ts` |
| AC-U03-22 | REQ-U03-32 | TC-E2E-DEVUI-007, TC-E2E-014 | Đạt trên Chromium: 18 tổ hợp 1366×768 × DPI mô phỏng 100/150/200 % × chữ 100/150 % × vi/en/vi-XA, 0 tràn ngoài quy tắc. DPI Windows thật chưa chạy | `e2e/develop/layout-a11y.spec.ts` |
| AC-U03-23 | REQ-U03-33 | TC-UNIT-DEVUI-022 | TC-UNIT-DEVUI-022 đạt (3 ca): mới nhất thắng, hướng dẫn đúng anchor, bỏ qua trong phiên. Banner gắn vào panel phải và nhận sự kiện DOM `develop:warning`. Chưa có nguồn R06/F05 phát sự kiện này trong ứng dụng | `ui/tests/develop/banner.test.ts`; `ui/src/lib/develop/WarningBanner.svelte` |
| AC-U03-24 | REQ-U03-34 | TC-UNIT-DEVUI-023 | Một phần: TC-UNIT-DEVUI-023 xanh; long task chưa đo trên WebView2 | `ui/tests/develop/commit.test.ts` |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-DEVUI-001…023, TC-UNIT-HIST-001, TC-UNIT-CRV-001, TC-E2E-DEVUI-001…007, TC-PERF-DEVUI-001…004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-U03-02: 120 slider, input→IPC | (tham khảo) | | Tier C | |
| Bench T-U03-02 (tham khảo): input → IPC, 120 control, mock IPC | ≤ 4 ms p95 | p50 0,060 / p95 0,110 / max 0,437 ms (n = 1000), không tính chờ rAF | jsdom, WSL2, Ryzen 9 9950X3D | Đạt trên mock |
| Bench T-U03-02 (tham khảo): undo 30 trường → 120 control | ≤ 16 ms p95 | p50 0,245 / p95 0,419 / max 0,889 ms (n = 100), không layout/paint | jsdom, WSL2, Ryzen 9 9950X3D | Đạt trên mock |
| Slider → present p95 | ≤ 16 / 33 / 60 ms (A/B/C) | | Tier A/B/C | |
| Input → IPC p95 (TC-PERF-DEVUI-001) | ≤ 4 ms | 14,3 ms (121 mẫu, tính cả chờ rAF) | Chromium/WSL2, IPC giả lập | Không đạt trên phép đo này |
| Khung nhận → present p95 | ≤ 6 ms | | Tier B | |
| Long task > 50 ms khi kéo | 0 | 0 (kéo 2 s) | Chromium/WSL2, IPC giả lập | Đạt trên giả lập |
| Cập nhật control (TC-PERF-DEVUI-003) | ≤ 16 ms p95 | 2,8 ms (100 lần, 30 trường, 169 control, 0 patch ngược) | Chromium/WSL2, IPC giả lập | Đạt trên giả lập |
| Mount Develop `advanced` (TC-PERF-DEVUI-004) | ≤ 150 ms p95 | 144,2 ms (10 lần), heap tăng tối đa 2,38 MiB. Lượt trước 483,1 ms | Chromium/WSL2, IPC giả lập | Dao động. Cần đo Tier B |
| Histogram sau khung final | ≤ 50 ms | | Tier B | |

Máy chạy Chromium: AMD Ryzen 9 9950X3D, WSL2 Linux 6.18.58.1. Các phép đo WebView2 và driver GPU thực của từng Tier còn mở.

## 3. Golden/Ảnh
- Không áp dụng (không biến đổi pixel). Ảnh chụp panel 3 chế độ × vi/en/vi-XA đính kèm: ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ key `edit.control.*`, `edit.panel.*`, `edit.histogram.*`, `edit.curve.*` (UI), `edit.grading.wheel_reset`, `edit.crop.tool`  - [ ] tooltip 4 trường mọi control  - [ ] guide anchor hợp lệ  - [ ] axe 0 serious/critical, NVDA curve/wheel, bàn phím

## 5. Hiến chương
- [ ] Điều 2, 3.2, 3.4, 5, 6.1, 11, 12.1, 13

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U03-01…09 đã đóng bởi CHG-0022 (spec §9). Theo dõi: bật `DEVUI_COVERAGE_STRICT=1` khi P05–P10 Done i18n (T-U03-16); `dev_get_histogram`/`dev_get_pixel_info` chưa có task core (spec §8, chờ P11); `Alt` xem mặt nạ Masking chờ CHG F04 do P09 mở (Q-U03-07); phản hồi beta về cuộn chuột đổi giá trị (Q-U03-04).
- T-U03-01: kiểm phủ báo `extra` = `/curve/{rgb,r,g,b}` vì schema P02 không có `x-literaw.neutral` cho các lá này nên `param_catalog` bỏ qua; `DEVUI_COVERAGE_STRICT=1` sẽ fail tới khi core bổ sung (trước T-U03-16).
- T-U03-02: spike 120 slider trên WebView2 Tier C **chưa đo** (không có máy Tier C); số ở §2 là jsdom, không thay cho spike. Core chỉ gộp History khi hai patch cách nhau ≤ 800 ms (`COALESCE_WINDOW`), nên một lần kéo dừng tay lâu hơn sẽ thành 2 bước, lệch REQ-U03-04; cần chủ P13 quyết định.
- T-U03-03: `ParamMeta` sinh từ core thiếu `kind`, `options`, `defaultRgb` (hợp đồng P02 `params.d.ts` có). `ControlFactory` nhận chúng nếu có và **ném lỗi** với enum chuỗi không có `options` (`/wb/mode`, `/tone/method`, `/demosaic/method`, `/exposure/hl_reconstruct` …). Core cần xuất các trường này trước khi dựng panel (T-U03-05 trở đi).
- T-U03-03: nhiều lá trong manifest có `i18n = null` (`/wb/mode`, `/geometry/crop/x` …) nên `ControlDescriptor.toolKey` là `ToolKey | null`, lệch hợp đồng `devui_types.ts`.
- T-U03-03: `formatNumeric` trả chuỗi có đơn vị và dấu phân nhóm ("5.500 K"), còn `parseNumeric` không nhận (control-mapping §4). `NumericField` (T-U03-05) phải điền sẵn ô nhập bằng số trần.
- T-U03-14: `geom_fit_crop` đọc params của phiên và không nhận `angle`, nên đổi góc/phối cảnh gửi 2 patch cùng `coalesceKey` (1 bước undo), không phải 1 patch nguyên tử như câu chữ REQ-P10-13. Theo REQ-P10-13, fit trả khung **lớn nhất**, nên xoay thẳng sau khi đã cắt nhỏ sẽ nới khung ra; UX cần xác nhận. JS khởi đầu 248 813 / 250 000 B gzip sau khi thêm chuỗi `edit.crop.*`.
- T-U03-08: `curve_sample` trả `r/g/b` là đường hợp thành `C_c∘F∘C_rgb∘P`, còn REQ-P06-12 ghi `r/g/b = C_c`. Editor gửi riêng mảng điểm của kênh R/G/B nên đường vẽ đi qua các điểm theo cả hai cách hiểu; chủ P06 cần chốt lại câu chữ hoặc mã. Ở kênh RGB, đường vẽ gồm cả parametric và Fade (đúng REQ-P06-12) nên có thể lệch khỏi các điểm khi hai nhóm này khác 0.
- T-U03-08: catalog không có `min/max` cho `/curve/parametric/splits`; khoảng của 3 tay nắm chép từ `params/validate.rs` vào `curve/geometry.ts`.
- T-U03-08: mã `TC-UNIT-CRV-001` trùng với SPEC-P06 (AC-P06-01); QA cần đổi một bên khi đưa vào `docs/08-qa`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___
