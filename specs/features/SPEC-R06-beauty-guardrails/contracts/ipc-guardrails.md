# Hợp đồng — IPC & sự kiện rào chắn (SPEC-R06)

> Lệnh Tauri và kiểu TypeScript sinh qua `tauri-specta` (F04); DTO camelCase. Dùng `sessionId` của EditSession và `faceId` của M03 (chuỗi hex thường 16 ký tự). Payload chỉ mang số đo tổng hợp; `FaceRef` có bbox chỉ thuộc layer đã lưu (P13, DEC-151).

## 1. Lệnh
| Lệnh | Vào | Ra | Ghi chú |
|---|---|---|---|
| `guard_list` | `{ sessionId }` | `{ warnings: Warning[], meter: { faceId, bars: MeterBars, plastic }[], context: ResolvedContext }` | dùng trạng thái mới nhất, danh sách rỗng hợp lệ |
| `guard_action` | `{ sessionId, rule, faceId?, action, preview: bool, expectedParamsVersion?: u32 }` | `{ diff: { path, from, to }[], paramsVersion: u32 }` | `preview = true` chỉ trả diff và version; commit bắt buộc gửi lại version đã xem; ngữ cảnh và cảnh báo vẫn phải hợp lệ |
| `guard_dismiss` | `{ sessionId, rule, faceId? }` | `()` | lấy mức từ cảnh báo hiện tại phía Rust; chỉ trong bộ nhớ |
| `guard_apply_full` | `{ sessionId, reportId }` | `{ paramsVersion: u32 }` | dùng báo cáo của phiên và version hiện hành; áp một lần khi giá trị thực sự đổi |
| `ret_get_metrics` (mở rộng R01) | `{ sessionId }` | đầu ra R01, điền `plastic`, `level` | REQ-R06-23; giữ các trường R01. `plastic` là mặt chính (0 khi chưa có số đo); `level` là max level hiệu lực (0 khi không có mặt) |

- `guard_action` chỉ nhận hành động sửa tham số đang được cung cấp. UI mở guide qua `why` và dùng `guard_dismiss` cho `dismiss`.
- Dùng `ipc_guard` và mã F04 hiện có: `E_NOT_FOUND` khi thiếu phiên, `E_INVALID_ARG` khi đối số không hợp lệ, `E_INVALID_STATE` khi cảnh báo, version hoặc báo cáo hết hiệu lực. Giữ lỗi sidecar của EditSession. Key lỗi là `common.error.<code>` (DEC-154).
- Commit qua đường EditSession/P13, kiểm version cùng thao tác ghi, một entry có nhãn `common.history.guard_*` nếu có diff. Trong bộ nhớ, path theo P02 (`/retouch/layers/<i>/params/<field>`); lịch sử P13 ghi RFC 6902. RFC 7396 của EditSession thay cả mảng `layers`: phải dựng từ snapshot hợp lệ và giữ layer/mask ngoài mục tiêu. Không phát lệnh ghi theo từng dòng diff.
- `reportId` là chuỗi định danh cục bộ trong phiên, gắn với version sau áp, ngữ cảnh và lựa chọn người dùng đã xác nhận; hết hiệu lực khi phiên đóng, version/ngữ cảnh đổi hoặc áp thành công. Báo cáo lô dùng `SyncReport.limited` của U08. Hành động "Áp đủ mức" chỉ áp ảnh đích trong EditSession.

## 2. Sự kiện
- `dev://guard-changed` `{ sessionId, paramsVersion, warnings: Warning[] }` — phát kết quả đánh giá đã debounce khi số đo/ngữ cảnh/mặt đổi. UI bỏ sự kiện từ version cũ và hoãn hiện/ẩn khi kéo (§3 guardrail-rules).
- `dev://guard-meter` `{ sessionId, paramsVersion, faceId, bars, plastic }` — theo số đo mới nhất, kể cả lúc kéo (tối đa một lần/150 ms).
- `dev://guard-limit` `{ sessionId, paramsVersion, reportId, report: LimitReport }` — khi phiên ảnh có tham số bị giữ lại. Chỉ xuất báo cáo sau commit thành công.
- `dev://guard-batch` `{ batchId, warning: Warning }` — G-10 một lần khi hoàn tất lô đủ điều kiện; UI gắn vào thông báo kết quả cùng id. `batchId` dùng JobId U08 hiện có, giữ nguyên `SyncReport` và các sự kiện `job://*`.

## 3. Nội bộ
- R06 phân giải profile; L04 cung cấp dữ liệu cho lớp gọi trong Rust. `ctx_resolve` riêng qua IPC hoãn sau v1.
- `limit(source, requested, ctx)` chạy trên đề xuất các lớp retouch đã định kiểu bởi R01–R05; trả tham số cùng `LimitReport`. App giữ đề xuất và diff cần thiết cho phiên; WebView không nhận snapshot đầy đủ.
- `evaluate` đọc số đo retouch đã gắn version và cập nhật trạng thái trong phiên. Bỏ qua hoặc đóng phiên không thêm History, không ghi `guard.dismissed` hay metadata mới. Đọc ngữ cảnh từ `meta.context_id` đã có hoặc `none`.
