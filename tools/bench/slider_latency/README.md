# Kiểm thử Develop và đo độ trễ slider (T-U03-15)

## Chromium với IPC giả lập

```sh
pnpm exec playwright test -c tools/bench/slider_latency/playwright.config.ts --project develop
pnpm exec playwright test -c tools/bench/slider_latency/playwright.config.ts --project latency --grep-invert TC-PERF-DEVUI-002
```

Các ca Develop chạy UI thật với ảnh và IPC giả lập, gồm ma trận viewport 1366×768,
DPI mô phỏng 100/150/200 %, chữ 100/150 % và vi/en/vi-XA. NVDA, hai màn hình DPI
khác nhau, kéo thả tệp từ Explorer và các phép thử dùng ảnh RAW/G3 thật cần Windows.

Các phép đo Chromium in JSON gồm số mẫu, p95 và long task hoặc heap. Bài undo
đếm số slider thực tế và kiểm tra không gửi patch ngược. Đối chiếu bài 120
control trong `ui/bench/develop/commit.bench.ts` và ghi rõ số control khi báo cáo.

## WebView2 trên Windows (TC-PERF-DEVUI-002)

1. Khởi chạy LiteRAW với WebView2 remote debugging (xem
   `tools/bench/shell/run-unelevated.ps1`). Mở một ảnh RAW 24 MP ở Develop,
   chọn fit-screen, tắt so sánh và để tab Develop ở tiền cảnh.
2. Chạy riêng trên từng máy Tier A, B và C. Ví dụ cho Tier B trong PowerShell:

   ```powershell
   $env:LITERAW_E2E_CDP = "http://127.0.0.1:9222"
   $env:LITERAW_BENCH_TIER = "B"
   pnpm exec playwright test -c tools/bench/slider_latency/playwright.config.ts --grep TC-PERF-DEVUI-002
   ```

3. Bài test ghép phiên bản từ IPC với generation của khung ChannelRaw và thời
   điểm canvas gửi lệnh vẽ WebGL. Ghi JSON (input→IPC, nhận→vẽ, input→vẽ, long
   task), cấu hình máy, GPU, driver, phiên bản WebView2 và tần số màn hình vào
   `verification.md` §2. Thời điểm gửi lệnh vẽ là mốc present phía ứng dụng.

## NVDA (TC-E2E-DEVUI-003)

Trong bản Windows mở ảnh có bốn điểm curve, dùng Tab vào điểm giữa, tăng
giá trị ra 5 nấc rồi kiểm tra câu đọc tiếng Việt và English. Kiểm tra tiếp
ba slider Hue, Saturation, Luminance của từng bánh xe bằng Tab và phím mũi tên.
