---
title: Preset và ngữ cảnh
order: 9
keywords: [preset, xmp, lut, ngữ cảnh, tone kem, tone hàn, film, mức độ, gói preset]
---
# Preset & ngữ cảnh

## Dùng preset {#preset}
1. Ở thanh bên trái chọn một preset (tone kem, tone Hàn, film, Tết/áo dài...), hoặc dùng ô tìm kiếm không dấu, lọc nguồn (Hệ thống / Cá nhân / Gói), gắn yêu thích và sắp xếp thư mục.
2. Rê chuột lên preset để xem trước nhanh trên ảnh hiện tại mà chưa ghi lịch sử.
3. Nhấn để áp preset; nhấn `Ctrl+Z` để hoàn tác. Preset chỉ ghi đè các thanh thuộc nhóm được chọn.
4. Bật **Giữ da tự nhiên** 50–70% với preset màu mạnh.

## Mức độ preset {#amount}
1. Kéo thanh **Mức độ** từ **0% đến 200%**:
   - **0%**: trả về đúng trạng thái ảnh trước khi áp preset.
   - **70–80%**: mức khuyến nghị để giữ màu da tự nhiên.
   - **100%**: đúng thiết kế gốc của preset.
   - **Trên 130%**: ứng dụng hiện cảnh báo không chặn vì dễ làm gắt màu và đổi màu da.
2. Đổi Mức độ liên tiếp trong vòng 3 giây sẽ gộp vào cùng một bước lịch sử; bạn vẫn có thể chỉnh lại Mức độ sau khi đóng và mở lại ảnh.
3. Khi bạn chỉnh tay một thanh thuộc nhóm preset đã áp (hoặc hoàn tác qua bước áp preset), thẻ Mức độ chuyển sang trạng thái **đã tách** và không còn điều chỉnh được.

## Áp preset một phần {#ap-mot-phan}
1. Mở chọn **Nhóm tham số** trên thẻ preset để chỉ áp phần bạn muốn (ví dụ chỉ **Màu sắc** hoặc **Ánh sáng & Tông**, không đụng **Cắt ảnh**).
2. Các nhóm **Ánh sáng & Tông**, **Màu sắc**, **Look & LUT**, **Chi tiết**, **Hiệu ứng** được chọn mặc định nếu preset có dữ liệu.
3. Các nhóm **Cân bằng trắng**, **Retouch**, **Quang học**, **Tỉ lệ cắt ảnh** mặc định **tắt** để tránh ghi đè ngoài ý muốn; hãy tích chọn khi bạn muốn áp.

## Chọn đúng ngữ cảnh {#ngu-canh}
| Ngữ cảnh | Tone gợi ý | Ghi chú |
|---|---|---|
| Cưới / pre-wedding | Kem, Hàn, cam đào, film | Cô dâu theo makeup nude/Hàn → da sáng mịn |
| Phóng sự cưới | Màu tự nhiên, film nhẹ | Ít retouch |
| Kỷ yếu | Hàn, kem, Nhật, vintage/cổ phục | Số lượng lớn, dùng Sync |
| Áo dài / Tết | Tết đỏ-vàng, kem, cam đào | Bảo vệ đỏ áo dài |
| Chân dung studio/beauty | Douyin, Hàn, kem | Retouch cao |
| Cafe / lifestyle | Kem, nâu tây, film | |
| Du lịch Đà Lạt/Hội An/biển | Nhật, mint/rêu, film, cam đào | |
| Street | Film Kodak, Morandi | |
Chọn ngữ cảnh ở **Ngữ cảnh chụp**, hoặc bật **Tự nhận ngữ cảnh**. Gợi ý chỉ là điểm xuất phát; gu thẩm mỹ phụ thuộc người chụp và khách.

> **Lưu ý:** các tone trong app là điểm xuất phát dựa trên nghiên cứu xu hướng; hãy kiểm tra trên ảnh thật.

## Nhập preset .xmp và LUT {#nhap-xmp-lut}
1. **Preset > Nhập**, chọn file `.xmp` (Lightroom/Camera Raw) hoặc cả thư mục.
2. LUT `.cube`: **Hồ sơ màu > LUT > Nhập**.
3. Một số thiết lập đặc thù Adobe có thể không tương thích; app báo mục nào bị bỏ qua.

## Lưu preset riêng {#luu-preset}
1. Chỉnh xong một ảnh, chọn **Preset > Lưu thiết lập hiện tại**.
2. Đặt tên, chọn thư mục và các nhóm tham số cần lưu (mặc định không lưu vùng cắt ảnh, mặt nạ, lớp retouch hay thông tin riêng tư của ảnh).
3. Preset mới lưu dạng `.literaw-preset.json` trong thư mục cá nhân và hiện ngay trong danh sách.

## Gói preset (.literaw-pack) {#goi-preset}
1. Chọn **Cài gói preset** và trỏ tới tệp `.literaw-pack` trên máy.
2. Gói có chữ ký hợp lệ của nhà phát hành hiển thị nhãn **Đã xác minh**; gói không có hoặc sai chữ ký hiển thị **Không rõ nguồn** và cần bạn xác nhận trước khi cài.
3. Khi xuất gói preset có kèm LUT cá nhân, ứng dụng luôn hỏi xác nhận trước khi nhúng LUT.
4. Chọn **Gỡ gói preset** để xóa sạch tệp của gói mà không ảnh hưởng tới preset cá nhân của bạn.
