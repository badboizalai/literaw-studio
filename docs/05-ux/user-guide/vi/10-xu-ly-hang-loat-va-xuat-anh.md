---
title: Xử lý hàng loạt và xuất ảnh
order: 10
keywords: [sync, hàng loạt, xuất, resize, sRGB, watermark, đặt tên]
---
# Xử lý hàng loạt & xuất ảnh

## Hàng loạt {#hang-loat}
**Quy trình 200 ảnh kỷ yếu cùng ánh sáng**
1. Chỉnh kỹ **1 ảnh đại diện** (cân bằng trắng, tông, preset).
2. Chọn tất cả ảnh (Ctrl+A) rồi **Đồng bộ** (Ctrl+Shift+S).
3. Chọn nhóm cần đồng bộ: cân bằng trắng, tông, màu; **bỏ Crop và Mask**.
4. Dùng **Cân bằng phơi sáng loạt** nếu ảnh lệch sáng.
5. Kiểm tra vài ảnh đại diện, chỉnh riêng ảnh lệch.
6. Retouch kỹ chỉ các ảnh được khách chọn.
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

## Lỗi thường gặp {#loi-thuong-gap}
- Màu xỉn trên web: xuất nhầm Adobe RGB, chuyển sang sRGB.
- Ảnh mờ khi phóng quá gốc: không tăng kích thước quá nguyên bản.
- Không ghi được file: kiểm tra quyền ghi và dung lượng ổ đĩa.
