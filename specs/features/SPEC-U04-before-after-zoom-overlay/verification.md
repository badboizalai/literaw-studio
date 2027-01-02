---
id: VER-U04
spec: SPEC-U04
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-U04

> Skeleton — điền khi các task Done. Ô trống = chưa chạy; không điền ước lượng.

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng (link CI/artifact) |
|---|---|---|---|---|
| AC-U04-01 | REQ-U04-01 | TC-UNIT-VIEW-001, TC-UNIT-VIEW-016, TC-UNIT-VIEW-017, TC-E2E-VIEW-005, TC-E2E-VIEW-006 | Đạt ở unit + Playwright WebGL2 (core giả): nhận `ChannelRaw` + `dev://preview-frame`, gọi `dev_frame_consumed` cho mỗi khung, kể cả khung bị bỏ qua, lọc `gen`/session cũ khi đổi ảnh nhanh. Chưa chạy E2E trên WebView2 + decoder thật | `ui/tests/canvas/frames.test.ts`, `ui/tests/develop/openImage.test.ts`, `ui/e2e/develop/open-edit.spec.ts` |
| AC-U04-02 | REQ-U04-02 | TC-UNIT-VIEW-002, TC-E2E-VIEW-001 | Unit và Playwright Chromium đạt (WebGL2, core giả): bảng ô 1 px ở DPR 1,5 khớp RGBA ở 100 % và 200 %. Chưa chạy WebView2 | `ui/e2e/canvas/zoom-pixel-exact.spec.ts`; `pnpm exec playwright test -c ui/e2e/fixtures/canvas/playwright.config.ts` |
| AC-U04-03 | REQ-U04-03, -04 | TC-UNIT-VIEW-003, TC-E2E-VIEW-002 | Unit và Playwright Chromium đạt: tâm dấu ảnh giữ trong 1 px CSS khi nhấn `Z`, các phím thu phóng cho đúng bậc trong khi chưa có khung mới từ core. Chưa chạy WebView2 | `ui/e2e/canvas/zoom-pixel-exact.spec.ts` |
| AC-U04-04 | REQ-U04-05, -06 | TC-PERF-VIEW-001, TC-PERF-PYR-002, TC-UNIT-VIEW-004, TC-E2E-VIEW-005 | Một phần: TC-UNIT-VIEW-004 và nối `sendViewport` → `dev_set_viewport` (`settled`) trong `DevelopCanvas` đạt; PERF và tile L0 chưa chạy | `ui/tests/canvas/viewportSync.test.ts`, `ui/e2e/develop/open-edit.spec.ts` |
| AC-U04-05 | REQ-U04-07 | TC-UNIT-VIEW-005 | Đạt (hàm thuần; sự kiện kéo/phím/cuộn trong `attachNavigation`, chưa gắn vào AppShell) | `pnpm test` (ui/tests/canvas) |
| AC-U04-06 | REQ-U04-08, -13 | TC-UNIT-VIEW-006, TC-PERF-VIEW-002, TC-E2E-022 | Unit và Playwright Chromium đạt: khung Trước chuẩn bị khi rảnh, giữ/nhả phím đổi đúng pixel, chỉnh phơi sáng vẫn xem được khung Trước, thao tác xem không gửi `dev_set_params`. Chưa đo p95 trên Tier B hoặc chạy WebView2 với core thật | `ui/e2e/canvas/compare.spec.ts` |
| AC-U04-07 | REQ-U04-09, -10 | TC-UNIT-VIEW-007, TC-E2E-VIEW-003 | Unit và Playwright Chromium đạt: framebuffer chia dọc/ngang khớp từng pixel với hai khung tham chiếu ở 100 %. Kéo hoặc dùng phím dời thanh chia không gọi core. Chưa đo FPS hoặc chạy WebView2 | `ui/e2e/canvas/compare.spec.ts` |
| AC-U04-08 | REQ-U04-11 | TC-UNIT-VIEW-008 | Đạt ở unit (một `ViewTransform` cho hai khung; chưa nối `attachNavigation` thật) | `pnpm test` (ui/tests/canvas/compare) |
| AC-U04-09 | REQ-U04-12 | TC-GOLD-VIEW-001, TC-INT-VIEW-001 | Một phần: TC-INT-VIEW-001 đạt; TC-GOLD-VIEW-001 mới chạy trên chuỗi CPU có N09/N10D/N11 thật, node khác là stub (gồm N17), ảnh tổng hợp; chưa kiểm biên crop/xoay và ảnh RAW | `cargo test -p literaw-core --test compare` |
| AC-U04-10 | REQ-U04-14 | TC-UNIT-VIEW-009 | Đạt (IPC giả: chỉ có `dev_compare_set`; UI không ghi sidecar) | `pnpm test` (ui/tests/canvas/compare) |
| AC-U04-11 | REQ-U04-15 | TC-UNIT-VIEW-010, TC-INT-VIEW-002 | Chưa chạy | |
| AC-U04-12 | REQ-U04-16, -17 | TC-UNIT-VIEW-011, TC-INT-VIEW-003, TC-E2E-VIEW-004, TC-E2E-011 | Unit và tích hợp P10 đạt. Playwright Chromium đạt cho phần canvas của TC-E2E-VIEW-004 và TC-E2E-011: mép mask sai lệch ≤ 1 px CSS ở 37 %, 100 %, 200 % và sau pan; kiểm màu red, xám bw và nạp lại PNG theo phiên bản. Fixture cấp mode qua hook test. Chưa chạy bảng Mask/CORS trên WebView2, tay nắm radial hoặc đo độ trễ sau tải | `cargo test -p literaw-core --test compare`, `ui/tests/canvas/maskOverlay.test.ts`, `ui/e2e/canvas/mask-overlay.spec.ts` |
| AC-U04-13 | REQ-U04-18 | TC-UNIT-VIEW-012, TC-E2E-VIEW-008 | Đạt ở unit + Playwright (đã nối công cụ hút WB và HSL TAT vào `CanvasToolHost` với tọa độ L0 trong `DevelopCanvas`) | `ui/tests/canvas/toolHost.test.ts`, `ui/e2e/develop/open-edit.spec.ts` |
| AC-U04-14 | REQ-U04-19 | TC-UNIT-VIEW-013 | Một phần: canvas (khung P + tối 60 %) đạt; chưa nối `geom_view_map` (T-U04-06) và công cụ Crop (T-U03-14) | `pnpm test` (ui/tests/canvas/toolHost) |
| AC-U04-15 | REQ-U04-20 | TC-UNIT-VIEW-014, TC-UNIT-VIEW-018, TC-E2E-VIEW-007, TC-E2E-012 | Các TC trước đạt. Phần canvas của TC-E2E-012 đạt trên Playwright Chromium: sự kiện `gpu_lost` giả giữ pixel cũ và hiện trạng thái tải đến khi khung mới đến. Chưa chạy GPU/DirectML mất thiết bị thật | `ui/tests/canvas/imageCanvas.test.ts`, `ui/tests/develop/openImage.test.ts`, `ui/e2e/develop/open-edit.spec.ts`, `ui/e2e/canvas/a11y-and-degraded.spec.ts` |
| AC-U04-16 | REQ-U04-21, -22 | TC-UNIT-VIEW-015, TC-E2E-021, TC-E2E-013 | Unit và phần Chỉnh sửa của TC-E2E-021/013 đạt trên Playwright Chromium: nhãn canvas/thanh chia đúng vi/en, thanh chia nhận focus, axe có 0 lỗi serious/critical. Ô nhập số và sự kiện `isComposing` chặn các phím canvas. Chưa kiểm IME thật trên WebView2, luồng mở/chỉnh/xuất chỉ bằng bàn phím hoặc axe trên các màn hình khác | `ui/e2e/canvas/a11y-and-degraded.spec.ts` |
| AC-U04-17 | REQ-U04-23 | TC-PERF-VIEW-003 | Chưa chạy | |

**TC mới đề xuất bổ sung `docs/08-qa`:** TC-UNIT-VIEW-001…018, TC-INT-VIEW-001…003, TC-GOLD-VIEW-001, TC-E2E-VIEW-001…008, TC-PERF-VIEW-001…004.

## 2. Ngân sách
| Chỉ số | Mục tiêu | Thực đo | Máy | Đạt |
|---|---|---|---|---|
| Spike T-U04-01: upload + present (B SharedBuffer / C3 Channel — ADR-012) | (tham khảo) | Chưa đo: harness `spikes/u04-present` sẵn sàng, cần chạy trên WebView2 Tier B/C | Tier B/C | — |
| Giữ `\` → Trước p95 | ≤ 100 ms (chuẩn bị) / ≤ 300 ms | Cold 24MP: 123,2 ms (canvas 1960×1220), 128,7 ms (2574×1424), 50 lần mỗi lượt; nhả phím p95 3,7 ms. Warm: không có mẫu hợp lệ (không thấy khung Trước nhận trước khi nhấn) | A (tham khảo) | Chưa (chưa đo Tier B) |
| Pan/zoom/thanh chia FPS p5 (lệnh vẽ, không phải PresentMon) | ≥ 55 | 61MP, canvas 1960×1220: 98 / 69 / 93; canvas 2574×1424: 143 / 92 / 270 | A (tham khảo) | Chưa (chưa đo Tier B, chưa có PresentMon) |
| Tile L0 đầu tiên p95 | ≤ 200 ms | Không có mẫu: app không phát ROI tile L0 | A | — |
| Nhận khung → present p95 | ≤ 6 ms | Chi phí UI 5,7 ms; nhận → vẽ 7,1 ms; 300 khung 3000×2000 (lớn hơn khung 2560×1440 của AC-U04-17; app không phát khung cỡ đó) | A (tham khảo) | Chưa |
| VRAM khung Trước | ≤ 64 MB | Không đo được: app chạy CPU, ledger `vramUsedMb` = 0; chưa đo texture WebView2 | A | — |

Điều kiện đo 2027-01-02: Ryzen 9 9950X3D, 32 GB RAM, RTX 5070 Ti driver 32.0.16.2124,
màn hình 2560×1440 (GPU rời báo 280 Hz; màn phụ 1920×1080 240 Hz), Windows 10.0.26300,
WebView2 159.0.4402.78, DPR 1, bản release từ e31e1625, profile tạm, DNG tổng hợp
6000×4000 và 9504×6336, Exposure khác mặc định ở các ca peek/present/FPS 2574×1424
(ba ca FPS 1960×1220 chạy với Exposure mặc định). App báo **GPU: CPU**
("Không tìm thấy card đồ họa phù hợp"), nên đây không phải số đo đường GPU;
nhãn này sai: khung vẫn dựng trên GPU (SPEC-P11 verification §6.3), nên cần đo lại.
Đây là máy Tier A, không thay được Tier B/C.
Mở thư mục bằng cách trả lời IPC `lib_pick_folder` từ harness (không qua hộp thoại native).
Chi phí present đo bằng probe của harness trong vòng lặp riêng vì ca `ui` từ chối khung 3000×2000.

## 3. Golden/Ảnh
- TC-GOLD-VIEW-001: khung Trước (original, pre_retouch) vs render tham chiếu — người duyệt: Imaging Lead ___

## 4. i18n / Tooltip / Guide / A11y
- [ ] vi/en đủ `view.compare.*`, `view.canvas.*`, `view.zoom.menu`  - [ ] tooltip 4 trường  - [ ] guide anchor  - [ ] axe, separator bàn phím, họa tiết cảnh báo, reduced motion

## 5. Hiến chương
- [ ] Điều 1, 2, 3.1, 3.4, 4, 7.3, 11, 12.1

## 6. Vấn đề tồn đọng & ngoại lệ
- Q-U04-01…08 đã chốt (CHG-0033). `variant`/`roi?` của `dev://preview-frame`: CHG-0044 (Approved).
- T-U04-06: luồng render của phiên gọi callback `render` cho khung Trước với tham số riêng và `gen` chung (`cargo test -p literaw-app --test open_nonblocking --test frames_order`). Callback đó chưa có bản thật (node graph + sink C3), nên UI chưa nhận khung Trước nào. `show` có thể chờ tới 50 ms trước khi bắt đầu render; chưa đo với ngân sách 300 ms (TC-PERF-VIEW-002).
- T-U04-06: `geom_view_map` trả `E_INVALID_STATE` khi ảnh chưa decode xong (CHG-0046). Tiêu cự EXIF chưa được truyền vào nên phối cảnh dùng mặc định 28 mm; phải khớp với `GeomMap` của renderer khi có N17.
- T-U04-03 (câu hỏi mở, F04 + P11): `PREVIEW_FRAME_C` (F04 `binary-frames.md` §2) chỉ đăng ký codec QOI/JPEG, trong khi ADR-012/DEC-175 chọn C3 = RGBA8 thô với header 32 B `LRPF`. `parsePreviewFrame` đọc header theo F04 và trả `codec` nguyên trạng; `FrameSource` cho Channel chờ chốt định dạng (T-P11-15).
- T-U04-03: key `view.canvas.{aria,loading}` đặt là `common.canvas.{aria,loading}` vì `locale.schema.json` (F05) chỉ cho tool-leaf ngoài `common` (tiền lệ CHG-0028 `common.mask.*`). `view.compare.label.*`, `view.compare.mode.*` (T-U04-07) vướng cùng luật.
- T-U04-03: unit test dùng WebGL giả; shader thật, pixel-exact ở 100 % (TC-E2E-VIEW-001) và chi phí nhận khung → present gồm bản sao CPU mỗi khung (TC-PERF-VIEW-003) chưa đo.
- T-U04-07: nhãn so sánh đặt là `common.compare.label.*` (cùng luật schema F05 như `common.canvas.*`); không thêm `view.compare.mode.*` vì `common.canvas.aria` đã chứa chữ chế độ.
- T-U04-13 (CHG-0085): đã gắn `DevelopWorkspace` (tải động qua `import()`, JS khởi đầu 245 385 / 250 000 B gzip) → `DevelopCanvas` → `ImageCanvas` vào `AppShell` cho module `edit`; Enter/nhấp đúp từ Thư viện mở qua `dev_open_image` (`KeyE` mở Loupe); nối `openImage` (`ChannelRaw` header `LRPF` + `dev://preview-frame` + `dev_frame_consumed` với `sessionId` và `generation`), `EmbeddedCrossfade`, `sendViewport` → `dev_set_viewport`, `Filmstrip`, `dev_close_image` tuần tự khi đổi ảnh, trạng thái trống/đang tải/lỗi `dev://open-failed`, `compareShortcuts`/`zoomShortcuts`/`J`/`W`, và công cụ hút WB + HSL TAT trên `CanvasToolHost`. Kiểm chứng xanh: `ui/tests/develop/openImage.test.ts` (3/3), toàn bộ Vitest UI (111 tệp, 756/756), Playwright WebGL2 `ui/e2e/develop/open-edit.spec.ts` (4/4) + `ui/e2e/library/library.spec.ts` (2/2) + `e2e/{help,i18n,preset}` (38 đạt, 5 bỏ qua có sẵn). **Còn thiếu:** E2E trên WebView2 Windows với decoder/renderer thật, sink `SharedBuffer` (T-P11-21), đo FPS/thời gian khung thật, render khung Trước thật (T-U04-06), và bảng/CORS overlay mask (T-M01-12).
- T-U04-07: ở chế độ cạnh nhau, `attachNavigation` lấy tâm zoom theo cả vùng làm việc nên Ctrl+cuộn/`Z` trên khung phải (dưới) lệch một nửa khung; công cụ canvas chỉ phủ khung Đã chỉnh. Cần sửa khi mở chế độ cạnh nhau.
- T-U04-07: chưa phát `compare:peek` cho tour U07 (đề xuất trong `ipc-onboarding.md`).
- T-U04-09: `maskOverlay.ts` + `mask.glsl` và lớp 3 trên `ImageCanvas.svelte` đã có unit test (`TC-UNIT-VIEW-011`, WebGL giả + loader tiêm vào); chưa có kiểm thử WebGL thật/WebView2 trên Windows (`TC-E2E-VIEW-004`, `TC-E2E-011`). Hai khoảng trống tích hợp còn lại ngoài phạm vi T-U04-09: (1) `crates/literaw-app/src/ipc/mask_overlay.rs` trả PNG qua `literaw://mask/…` chưa gắn `Access-Control-Allow-Origin` nên `img.crossOrigin = "anonymous"` → `texImage2D` trên WebView2 (`http://literaw.localhost`) sẽ cần bổ sung header CORS ở phía protocol M01; (2) bảng/phím `O` của M01 (`T-M01-12`) chưa làm nên hiện chưa có mã sản phẩm nào truyền prop `maskOverlay` vào `ImageCanvas`.

## 7. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  UX Lead: ___
- T-U04-05: `CanvasTool` thêm thành viên tùy chọn `deactivate?()` (AC-U04-13 cần; contract U03 `devui_types.ts` chưa có).
- T-U04-05 (câu hỏi mở): chưa có IPC yêu cầu core render khung P (chưa crop). `ImageCanvas` nhận `uncropped={width,height,crop,angle}` và `source` từ cha; T-U04-06/T-U03-14 phải cấp.
