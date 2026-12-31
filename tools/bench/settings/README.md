# Kiểm chứng Cài đặt trên Windows

Dùng bản release, tài khoản thử nghiệm và bản sao dữ liệu mẫu. Ghi mã commit, phiên bản Windows/WebView2, CPU, RAM, model GPU, driver, backend, độ phân giải và DPI cùng từng kết quả. Lưu trace, ảnh chụp và số đo thô cùng bằng chứng trong verification SPEC-U09.

## Hiệu năng

- **TC-PERF-SET-001**. Trên máy Tier B hai GPU, mở ảnh RAW 24 MP và tạo 30 mục History. Đo từ xác nhận đổi GPU đến khung ảnh đầu tiên được trình bày trên adapter đích. Đối chiếu adapter bằng `app_get_info`, trace render và provider AI ở chế độ `follow_pipeline`. So tham số, History và sidecar trước/sau. Với lỗi khởi tạo có kiểm soát, đo cả đường hoàn nguyên đến khi ảnh hiện lại trên adapter cũ và toast xuất hiện. DX12 có ngưỡng 5 s. Ghi số đo Vulkan riêng.
- **TC-PERF-SET-002**. Trên Tier C, đặt preview Thấp rồi kéo một thanh chỉnh Develop liên tục 5 s với ảnh RAW 24 MP. Dùng trace P11 hoặc ghi timestamp khung preview được trình bày cho mỗi generation mới. FPS là số khung preview mới chia cho 5 s, yêu cầu ≥ 30. Kiểm tra đổi luồng sang 2 bằng TC-INT-SET-006 và đo thời gian pool có hiệu lực.
- **TC-PERF-SET-003**. Trên Tier B, xác nhận WebView2 chưa yêu cầu chunk SettingsPage trước khi mở. Để ứng dụng rảnh 60 s, đo working set của toàn cây tiến trình bằng lệnh bên dưới. Mở và đóng bằng Ctrl+, và Esc đủ 10 vòng, chờ màn hình hiện/ẩn hẳn mỗi vòng. Đo lại khi vừa trở về Thư viện và so chênh lệch với 10 MB. Giữ cùng PID và điều kiện đo trong hai lần.

```powershell
.\tools\bench\shell\idle.ps1 -AppPid (Get-Process literaw-app).Id -LogicalCpuCount ([Environment]::ProcessorCount)
```

Đối với TC-E2E-SET-001/002, ghi trace nhập liệu tới khung đầu tiên hiện Cài đặt hoặc đổi màu, ngôn ngữ, cỡ chữ. Giới hạn tương ứng là 300 ms và 200 ms. Đối với TC-E2E-SET-004, đo từ mở mục Lưu trữ đến số liệu đầu tiên (500 ms), rồi kiểm tra LRU về ≤ 1,8 GB. Đối với TC-E2E-019, cuộn lưới trong lúc xóa 3.000 thumbnail và 50 mask, đếm khung hiển thị và đối chiếu hash dữ liệu được bảo vệ. Với TC-E2E-018, thử chuyển 1 GB sang đường dẫn Unicode trên ổ thứ hai, đo so với Explorer, thử hủy và thử đích thiếu chỗ.

## Ma trận thiết bị và hỗ trợ tiếp cận

| Host | Backend | Kiểm tra |
|---|---|---|
| NVIDIA, AMD, Intel | DX12 và Vulkan | Liệt kê adapter/driver/VRAM, kết quả tự kiểm tra, đổi backend và hoàn nguyên |
| Intel + GPU rời | DX12 và Vulkan, hai chiều | TC-E2E-SET-003 và TC-PERF-SET-001 với ảnh thực |
| Tier C iGPU | DX12 | TC-PERF-SET-002 |
| Tier B | DX12 | TC-PERF-SET-003, 100/125/150/200% DPI và chuyển giữa hai màn hình khác DPI |

- **TC-E2E-SET-006/007, TC-E2E-013/021**. Dùng NVDA duyệt mọi mục bằng bàn phím và đổi một phím. Lưu Speech Viewer với nhãn, giá trị, thông báo xung đột và điểm trả focus. Bật từng bộ gõ Telex và VNI, gõ chữ có dấu khi đang ghi phím và kiểm tra không phát sinh override. Chạy axe trên WebView2 cho vi/en và sáng/tối, yêu cầu 0 lỗi nghiêm trọng.
- **TC-E2E-016**. Chặn mạng ngoài loopback, tắt các dịch vụ mạng tùy chọn, ghi lại kết nối toàn tiến trình khi duyệt và sửa cài đặt. Kiểm tra 0 kết nối ngoài máy và tệp cài đặt không chứa đường dẫn ảnh.

Bài kiểm tra Chromium dùng IPC giả lập. Chạy tại gốc repo bằng `pnpm exec playwright test -c e2e/settings`. Ảnh chụp 150% và trace lỗi nằm trong `target/e2e-settings`.
