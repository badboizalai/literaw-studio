---
title: Xử lý hàng loạt và xuất ảnh
order: 10
keywords: [sync, hàng loạt, xuất, resize, sRGB, watermark, đặt tên]
---
# Xử lý hàng loạt & xuất ảnh

## Hàng loạt {#hang-loat}
**Quy trình 200 ảnh kỷ yếu cùng ánh sáng**
1. Chỉnh kỹ **1 ảnh đại diện** (cân bằng trắng, tông, preset).
2. Trong Thư viện, chọn dải ảnh bằng Shift+bấm. Dùng Alt+bấm trên ảnh đại diện để đặt **Ảnh chủ**. Với bàn phím, dùng Ctrl+phím mũi tên để đưa con trỏ đến ảnh đã chọn, rồi nhấn Alt+Enter. Bấm **Đồng bộ chỉnh sửa** (Ctrl+Shift+S).
3. Chọn nhóm cần đồng bộ: cân bằng trắng, tông, màu; **bỏ Crop và Mask**.
4. Nếu ảnh lệch sáng hoặc lệch màu, chọn các ảnh rồi bấm **Khớp phơi sáng/WB…**. Chọn **Ảnh tham chiếu** (mặc định là ảnh chủ), giữ tích **Phơi sáng** và **Cân bằng trắng** hoặc bỏ một trong hai. Nên khớp trước khi chỉnh tông riêng từng ảnh vì phép đo lấy độ sáng trước bước chỉnh tông. Ảnh bị cắt sáng/tối quá nhiều, cần chỉnh quá 3 EV hoặc không có vùng trung tính được giữ nguyên và liệt kê trong **Kết quả hàng loạt**. Bấm **Hoàn tác lô** để trả lại thiết lập của các ảnh đã khớp.
5. Kiểm tra vài ảnh đại diện, chỉnh riêng ảnh lệch.
6. Retouch kỹ chỉ các ảnh được khách chọn.
**Chép/Dán**: chọn ảnh nguồn, nhấn Ctrl+Shift+C (hoặc bấm chuột phải và chọn **Chép thiết lập**) rồi xác nhận nhóm. Chọn một hoặc nhiều ảnh đích rồi nhấn Ctrl+Shift+V để dán bản chụp trong ứng dụng. Hộp thoại nhớ các nhóm từ lần chép gần nhất.

**Kết quả hàng loạt** cho biết số ảnh hoàn thành, bỏ qua và lỗi. Mở **Chi tiết** để xem lý do, hoặc chọn **Hoàn tác lô**. Tại Thư viện, Ctrl+Z hoàn tác nếu lô là thao tác chỉnh sửa gần nhất. Ảnh đã chỉnh tiếp sau lô được giữ nguyên.

**Áp preset cho tất cả**: chọn ảnh, chọn preset, Mức độ 70–80%.
**Đặt tên hàng loạt**: mẫu `{ten}_{so:3}` → Khach_001.

## Xuất ảnh {#xuat-anh}
1. Chọn ảnh, bấm **Xuất** (Ctrl+E).
2. Chọn preset:
| Mục đích | Cài đặt |
|---|---|
| Web/Facebook/Zalo | sRGB, cạnh dài 2048px, JPEG 85 |
| Instagram | sRGB, 1350px dọc, JPEG 85 |
| Giao khách | sRGB, nguyên kích thước, JPEG 90–95 |
| In | Adobe RGB/hồ sơ tiệm, 300 dpi, JPEG 95 hoặc TIFF |
3. Bật **Làm nét khi xuất** (Màn hình: Vừa).
4. **Đóng dấu bản quyền**: độ mờ 30–50%, góc dưới phải.
5. **Metadata**: xóa GPS khi đăng công khai.
6. Chọn thư mục và bấm **Xuất ảnh**. Có thể hủy giữa chừng.

## Hàng đợi {#hang-doi}
Mở mục **Xuất** để xem hàng đợi. Mỗi lúc chỉ một lô xuất chạy, lô xuất thêm đứng chờ; Đồng bộ và Khớp phơi sáng/WB chạy ngay.
- **Đổi thứ tự** lô đang chờ: kéo lên xuống, hoặc chọn dòng rồi nhấn Alt+↑/↓.
- **Tạm dừng / Tiếp tục**: ảnh đang dở được xuất lại từ đầu, ảnh đã xong giữ nguyên.
- **Hủy tác vụ** (hoặc Esc trên dòng đang chọn, rồi xác nhận): tệp đã xuất xong được giữ lại.
- **Thử lại ảnh lỗi**: mở danh sách ảnh lỗi của lô, sửa nguyên nhân rồi bấm nút này.

Nếu ứng dụng đóng khi còn việc dở, lần mở sau sẽ hỏi **Còn N tác vụ chưa xong**. Chọn **Tiếp tục**, **Xem** hoặc **Bỏ**; không có gì tự chạy trước khi bạn chọn. Thanh trạng thái hiển thị số tác vụ và tiến độ tổng.

## Lỗi thường gặp {#loi-thuong-gap}
- Màu xỉn trên web: xuất nhầm Adobe RGB, chuyển sang sRGB.
- Ảnh mờ khi phóng quá gốc: không tăng kích thước quá nguyên bản.
- Không ghi được file: kiểm tra quyền ghi và dung lượng ổ đĩa.
