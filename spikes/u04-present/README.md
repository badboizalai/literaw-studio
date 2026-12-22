# Spike T-U04-01 — upload + present trên WebView2 (SPEC-U04)

Đo nhận khung → present (2560×1440 RGBA8, khung tổng hợp) cho nguồn **B** (view tái dùng trên ring SharedBuffer) và **C3** (ArrayBuffer mới mỗi khung, như `Channel` thô), với hai đường upload: `texSubImage2D(Uint8Array)` và `createImageBitmap` → `texSubImage2D(bitmap)`.

Chạy trên Windows/WebView2 (Tier B/C): phục vụ thư mục này (`python -m http.server`) và mở `bench.html` trong WebView2; JSON hiện trong `<pre>` và `window.__result`. Lưu vào `results/<máy>.json`, rồi điền `verification.md` §2 và chốt đường upload.
Tự kiểm phần thống kê: `node --test spikes/u04-present/bench.test.mjs`.

Giới hạn: chưa đo trên máy Tier B/C (BLK-007); đo qua WebView2 thô, không qua host Tauri; `gl.finish()` chỉ xấp xỉ thời điểm present; B được mô phỏng bằng view tái dùng, chưa phải SharedBuffer thật.
