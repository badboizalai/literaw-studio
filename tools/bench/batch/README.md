# Kiểm chứng Hàng loạt & Hàng đợi (SPEC-U08) trên Windows Tier B

Dùng bản release (`--features tauri/custom-protocol`), tài khoản thử nghiệm và bản sao dữ liệu mẫu trên SSD nội bộ. Ghi mã commit, phiên bản Windows/WebView2, CPU, RAM, GPU, driver, backend và DPI cùng số đo thô vào `specs/features/SPEC-U08-batch-sync-group-queue/verification.md`.

## 1. Benchmark tự động (Rust & Python)

- **TC-PERF-BAT-001** (đồng bộ 200 sidecar, p95 < 3 s trên SSD Tier B):
  ```powershell
  cargo bench -p literaw-app --bench batch_sync
  ```
- **TC-PERF-BAT-002** (Tự đồng bộ — p95 ảnh chủ ≤ 33 ms và tăng ≤ 2 ms so với khi tắt trên 50 ảnh, kéo Exposure 10 s):
  ```powershell
  python3 tools/bench/batch/autosync.py off.csv on.csv
  ```
- **TC-PERF-BAT-006 & TC-INT-BAT-014** (khớp phơi sáng/WB trên `BATCH-MATCH-20` và `BATCH-200`, ≤ 20 s):
  ```powershell
  $env:LITERAW_BATCH_MATCH_20 = "D:\datasets\BATCH-MATCH-20\manifest.txt"
  cargo bench -p literaw-app --bench batch_match
  $env:LITERAW_BATCH_200 = "D:\datasets\BATCH-200\manifest.txt"
  cargo bench -p literaw-app --bench batch_match
  ```

## 2. E2E WebView2 và hiệu năng trên Windows Tier B

Chạy bộ Playwright (dùng lại fixture WebView2 trong `tools/bench/shell/fixture.ts`):

```powershell
$env:SHELL_APP = "target\release\literaw-app.exe"
$env:BATCH_200_DIR = "D:\datasets\BATCH-200"
$env:BATCH_UNICODE_DIR = "D:\Ảnh cưới\Chị Hạnh & Anh Minh"
pnpm exec playwright test -c tools/bench/batch/playwright.config.ts
```

- **TC-E2E-005** (200 ảnh; Playwright đo phần đồng bộ, hoàn tác, cuộn lưới, còn phần xuất làm tay): 5 lần đồng bộ nhóm mặc định (`p95 < 3 s`), 1 lần hoàn tác lô (`< 3 s`), cuộn lưới ≥ 30 FPS trong lúc thumbnail làm mới; xuất JPEG 2048 px, tạm dừng ở ảnh 57 (`≤ 2 s`, không còn `.tmp`), tiếp tục đủ 200 tệp, hủy ở ảnh 120 (`≤ 2 s`, p95 `≤ 200 ms`).
- **TC-PERF-BAT-005** (xuất 100 × 24 MP JPEG q90 2048 px): đo tổng thời gian (`≤ 6 phút`), peak working set toàn cây tiến trình (`≤ 2,5 GB`, tham khảo `tools/bench/shell/idle.ps1`), cuộn lưới `≥ 30 FPS` và p95 kéo slider ảnh đang mở `≤ 40 ms` trong suốt job.
- **TC-PERF-BAT-004** (retouch 100 ảnh chân dung → xuất JPEG 2048 px): chọn lần lượt 4 tập ảnh với Amount `80/100/100/120 %`, tổng thời gian `≤ 15 phút` Tier B. *Phụ thuộc:* yêu cầu model M03 ở `ship: true`, đường nạp `FaceSet` sản phẩm và đường dò điểm mụn R02 cho ảnh đích.
- **TC-E2E-016** (offline): Playwright chặn mạng ngoài loopback và mở hàng đợi; làm tay thêm đủ luồng đồng bộ + xuất, xác nhận 0 kết nối ngoài máy và `%LOCALAPPDATA%\LiteRAW\faces\faces.db` không tồn tại ở v1.
- **TC-E2E-018** (Unicode & log sạch): mở và đồng bộ thư mục `D:\Ảnh cưới\Chị Hạnh & Anh Minh\IMG 001.RAF`, quét toàn bộ `.jsonl` log và gói chẩn đoán — 0 khớp đường dẫn/tên tệp người dùng hay tên nhóm nhập tay.

## 3. Khả năng truy cập (NVDA & axe-core)

- **TC-E2E-BAT-007 & TC-E2E-021** (Playwright chỉ quét axe; phần bàn phím + NVDA làm tay): dùng NVDA và chỉ bàn phím đi qua chuỗi `Ctrl+Shift+C` → chọn nhóm → `Ctrl+Shift+V` → mở Hàng đợi (`SCR-07`) → `Alt+↑/↓` đổi thứ tự → Tạm dừng → Hủy (`Esc`). Lưu NVDA Speech Viewer xác nhận không lạc focus và `aria-live` đọc tiến độ `≤ 1 lần/5 s`. Chạy `axe-core` trong WebView2 ở cả `vi` và `en`, yêu cầu 0 vi phạm `serious`/`critical`.

## 4. Kiểm tra logic đo lường cục bộ (WSL/CI không cần WebView2)

```bash
pnpm exec playwright test -c tools/bench/batch/playwright.config.ts e2e/batch/timing.spec.ts
python3 tools/bench/batch/autosync.test.py
```
