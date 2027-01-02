# Benchmark canvas SPEC-U04

Chạy bản release trên từng máy Windows Tier A/B/C theo bảng NFR. Dùng một
profile thử, bản sao RAW sáng có chi tiết và một ảnh đang chỉnh với Exposure
khác mặc định. Mở Develop ở 100 %, tắt chia đôi và để cửa sổ ở tiền cảnh trước
mỗi lệnh. Tier C dùng Preview Low. Ghi cấu hình máy, GPU, driver, độ phân giải,
DPR, tần số và commit cùng JSON. Bật cổng CDP cục bộ theo
[`run-unelevated.ps1`](../shell/run-unelevated.ps1).

```powershell
$env:LITERAW_E2E_CDP = "http://127.0.0.1:9222"
$env:LITERAW_BENCH_TIER = "B"
$env:LITERAW_BENCH_HOST = "<CPU, RAM, GPU, driver, màn hình, tần số, commit>"
node tools/bench/canvas/run.mjs pan
```

- Ảnh 61 MP: chạy riêng `pan`, `zoom` (5 s mỗi ca), `divider` (2 s) và
  `tiles` (30 lần nếu có L0). Đối chiếu FPS p5 ≥ 55 và tile p95 ≤ 200 ms trên
  Tier B. JSON ghi số lần gửi viewport, thời điểm dừng và lần gửi settled.
  Kiểm vùng đen riêng với ảnh thử, vì trace vẽ không đọc pixel.
- Ảnh 24 MP: chạy `warm` và `cold` (50 lần mỗi ca), `ui` (300 lượt thay đổi
  Exposure qua IPC) và `vram`. Dùng bản sao vì ca `ui` ghi chỉnh sửa vào
  sidecar. So p95 giữ phím với 100/300 ms trên Tier B, nhả phím ≤ 16 ms.
  `cold` gửi `off` cho core và đợi generation Trước mới, kể cả khi UI đang
  giữ texture cũ. Kiểm nhãn và History riêng khi nghiệm thu.
- `ui` yêu cầu khung truyền gần 2560×1440 RGBA8 (±10 % mỗi chiều). Số liệu
  tách thời gian từ bản sao vào canvas đến gửi lệnh vẽ và chi phí UI đo được
  (bản sao canvas + đoạn WebGL từ clear đến hết callback). Chi phí này chưa
  bao gồm các bản sao trước canvas, lớp công cụ vẽ trước clear hoặc DWM.
  `vram` lấy chênh lệch đỉnh trong 5 snapshot ledger khi đang giữ phím.
  Ledger chưa tính texture WebView2, nên cần thêm số đo GPU của tiến trình
  WebView2 để kiểm ngân sách tổng ≤ 64 MB.
- Thu PresentMon trong lúc chạy từng ca pan/zoom/divider với
  `--v1_metrics --process_name msedgewebview2.exe --output_file <file>`.
  Giữ header và lọc CSV theo khoảng tương tác `start`–`end` (Unix ms trong
  JSON, đồng bộ với đồng hồ capture; có thể dùng `--date_time`). Chọn PID
  và `SwapChainAddress` của bề mặt đang tương tác, rồi chạy
  `node tools/bench/canvas/run.mjs presentmon <csv> <pid> <swap-chain>`.
  Số rAF/WebGL và số present thực phục vụ hai phép đo riêng.
  [Tùy chọn PresentMon](https://github.com/GameTechDev/PresentMon/blob/main/README-ConsoleApplication.md)

`node --test tools/bench/canvas/metrics.test.mjs` kiểm phép tính và lọc bằng
trace tổng hợp. `null` biểu thị thiếu mẫu. Renderer hiện tại ép yêu cầu tile
về L1 và preview queue gửi `roi: None`; ca `tiles` sẽ báo thiếu mẫu.
