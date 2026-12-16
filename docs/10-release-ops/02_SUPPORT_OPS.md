# 02 — Vận hành hỗ trợ
- **Mục đích**: Kênh hỗ trợ, SLA, FAQ, gói chẩn đoán, known issues.
- **Chủ sở hữu**: PM + QA/Release. **Trạng thái**: Draft
- **Liên kết**: `01_RELEASE_PROCESS.md`, `../09-devops/05_OBSERVABILITY.md`

## 1. Kênh hỗ trợ
| Kênh | Dùng cho | Thời gian | Ghi chú |
|---|---|---|---|
| Zalo OA | Hỗ trợ chính, kích hoạt/thanh toán | 9:00–21:00 T2–CN | Chatbot FAQ + chuyển người |
| Facebook Group | Cộng đồng, chia sẻ preset, báo lỗi | Cộng đồng | Mod duyệt; thread "Known issues" ghim |
| Email `support@…` (TBD) | Hồ sơ lỗi, hóa đơn, pháp lý | 1–2 ngày làm việc | Hệ thống ticket (Help Scout/Freshdesk/GitHub Issues riêng tư) |
| In-app | "Báo lỗi", "Trợ giúp" | — | Đính kèm gói chẩn đoán tuỳ chọn |
| GitHub Issues (công khai) | Chỉ khi có repo công khai cho plugin/preset format | — | Tuỳ |

## 2. Phân loại & SLA
| Mức | Ví dụ | Phản hồi đầu | Giải pháp mục tiêu |
|---|---|---|---|
| S1 | Mất ảnh/edit, không mở được app, lỗi thanh toán/kích hoạt | 2 giờ làm việc | Workaround 1 ngày; fix theo hotfix P0/P1 |
| S2 | Tính năng chính lỗi, RAW của máy cụ thể không mở | 1 ngày | 7 ngày hoặc train kế tiếp |
| S3 | Lỗi nhỏ, thắc mắc dùng | 2 ngày | train kế tiếp / trả lời |
| S4 | Đề xuất tính năng | 5 ngày | đưa vào backlog |
Quy trình: Tiếp nhận → gắn nhãn (version, camera, GPU, mức) → tái hiện → chuyển Jira/GitHub issue (ID `BUG-xxx`) → thông báo người dùng → đóng sau khi xác nhận.

## 3. FAQ khởi đầu
1. Cài xong mở lên báo thiếu WebView2? → cài Evergreen Runtime / dùng bản installer offline.
2. SmartScreen cảnh báo? → xem hướng dẫn "Vẫn chạy"; xác minh SHA256 và chữ ký số.
3. RAW của máy X không mở được? → gửi 1 file mẫu (tuỳ chọn) qua kênh hỗ trợ; ghi rõ model.
4. Ảnh Fuji X-Trans bị mờ/màu lạ? → kiểm tra phiên bản, bật demosaic chất lượng cao.
5. Tính năng AI chậm/không chạy? → kiểm tra driver GPU; DirectML cần DX12; có CPU fallback.
6. Làm sao đổi sang English? → Cài đặt → Ngôn ngữ (không cần khởi động lại).
7. Chuyển licence sang máy mới? → Deactivate trên máy cũ hoặc liên hệ hỗ trợ.
8. Edit của tôi lưu ở đâu? → file `.literaw.json` cạnh ảnh gốc; sao lưu cùng ảnh.
9. Có đọc được preset Lightroom không? → có, `.xmp`; lưu ý khác biệt tham số.
10. Có thu thập dữ liệu ảnh/khuôn mặt không? → Không; xem Chính sách riêng tư.

## 4. Gói chẩn đoán (Diagnostic bundle)
Menu Trợ giúp → "Xuất gói chẩn đoán" tạo `LiteRAW-diag-YYYYMMDD-HHMM.zip` **cục bộ**, người dùng xem nội dung trước khi gửi.
| File | Nội dung | Riêng tư |
|---|---|---|
| `system.json` | OS build, CPU, RAM, GPU, driver, DirectML khả dụng, DPI, locale | không định danh |
| `app.json` | version, kênh, cấu hình (đã lược), trạng thái license (loại, không phải key) | key bị che |
| `logs/*.log` | 7 ngày log, đường dẫn đã scrub | scrub |
| `crashes/*.dmp` | minidump gần nhất (tuỳ chọn tick) | tick riêng |
| `sidecar_sample.json` | edit của ảnh đang lỗi (tuỳ chọn) | tick riêng |
| `raw_info.json` | make/model, kích thước, các tag kỹ thuật (không GPS) | loại GPS |
Không bao giờ có: ảnh, thumbnail, tên file gốc (băm hoá nếu cần tham chiếu).

## 5. Quy trình Known Issues
1. Lỗi đã tái hiện & chưa fix ≥ 2 báo cáo hoặc ảnh hưởng S1/S2 → thêm vào `KNOWN_ISSUES.md` (vi/en): ID, mô tả, phiên bản ảnh hưởng, workaround, trạng thái.
2. Hiển thị trong app (Trợ giúp → Sự cố đã biết) lấy từ manifest tĩnh trên CDN (cập nhật không cần release).
3. Cập nhật khi mỗi release; đóng khi fix được xác nhận.
4. Ghim trên Facebook group và Zalo OA.

## 6. Chỉ số hỗ trợ
Thời gian phản hồi đầu, thời gian giải quyết, CSAT (1–5), tỉ lệ ticket lặp lại → đưa vào FAQ/tooltip/sổ hướng dẫn; review hằng tháng cùng PM.

## 7. Hoàn tiền
Chính sách hoàn tiền (ví dụ 14 ngày): **[TBD — cần luật sư/Luật Bảo vệ quyền lợi người tiêu dùng xác minh]**.
