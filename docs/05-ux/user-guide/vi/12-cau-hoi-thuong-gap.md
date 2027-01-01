---
title: Câu hỏi thường gặp
order: 12
keywords: [faq, lỗi, chậm, gpu, raw, hỏi đáp]
---
# Câu hỏi thường gặp

## Chung {#faq-chung}
**App có cần internet không?** Không. Chạy hoàn toàn offline; kết nối chỉ dùng cho cập nhật, kích hoạt bản quyền, tải model AI (tùy chọn).

**Chỉnh sửa lưu ở đâu? Ảnh gốc có bị đổi không?** Lưu trong file `.literaw.json` cạnh ảnh; ảnh gốc không bị ghi.

**Tôi dùng được preset Lightroom không?** Có, nhập file `.xmp` (xem bài Preset & ngữ cảnh).

**Làm sao đổi sang tiếng Anh?** Bấm VI | EN ở góc phải hoặc Ctrl+Alt+L.

**Tôi muốn tắt tooltip?** Cài đặt > Hiện gợi ý khi di chuột.

**Da nhìn như nhựa?** Hạ Mức độ làm mịn, tăng Giữ kết cấu, dùng chế độ Tự nhiên.

**Khác nhau giữa Độ rực và Bão hòa?** Độ rực ưu tiên màu nhạt và ít đụng màu da; Bão hòa tăng đều mọi màu.

**Vì sao ảnh trên điện thoại khác trên máy tính?** Màn hình khác, chưa hiệu chuẩn; xuất sang sRGB và kiểm tra bằng Soft proof.

## Lỗi {#faq-loi}
| Hiện tượng | Cách xử lý |
|---|---|
| Không mở được RAW của máy mới | Cập nhật app, hoặc chuyển sang DNG |
| App chậm | Bật GPU (cập nhật driver); giảm chất lượng xem trước; đóng bớt ảnh |
| Không tìm thấy GPU | Cài driver mới; app vẫn chạy bằng CPU |
| Mask AI sai | Dùng Thêm/Trừ bằng cọ |
| Tính năng AI bị tắt | Tải model AI trong Cài đặt |
| Xuất bị lỗi | Kiểm tra quyền ghi và dung lượng ổ |
| Màu in khác màn hình | Dùng Soft proof và hồ sơ máy in của tiệm |
| Mất chỉnh sửa | Kiểm tra file `.literaw.json` còn bên cạnh ảnh |
Nếu vẫn lỗi, mở **Trợ giúp > Gửi báo cáo lỗi** (tùy chọn).

## Bộ nhớ đệm {#bo-nho-dem}

Bộ nhớ đệm giữ ảnh thu nhỏ, kết quả AI và tệp tạm để ứng dụng mở lại dữ liệu nhanh hơn. Trong **Cài đặt > Bộ nhớ đệm & thư mục**, bạn có thể xem dung lượng, đặt giới hạn riêng cho ảnh thu nhỏ và kết quả AI, hoặc xóa từng loại hay toàn bộ. Ứng dụng sẽ tạo lại dữ liệu cần thiết; ảnh gốc, preset và dữ liệu chỉnh sửa không bị xóa.

Bạn cũng có thể chuyển thư mục cache sang một thư mục trống. LiteRAW sao chép và xác minh dữ liệu trước khi chuyển sang vị trí mới rồi mới xóa bản cũ. Thư mục model và preset cũng có thể chuyển theo cách này. Thư mục log chỉ hiển thị đường dẫn, không chỉnh sửa được trong phiên bản này.

## Thay thư viện LibRaw {#thay-thu-vien-libraw}
LiteRAW Studio liên kết động với **LibRaw** theo giấy phép **LGPL-2.1-only**. Bạn có quyền tự biên dịch phiên bản LibRaw tương thích ABI và thay thế tệp `libraw.dll` trong thư mục cài đặt ứng dụng. Mã nguồn tương ứng, cấu hình biên dịch và hướng dẫn chi tiết được đặt trong `licenses/LibRaw/` cùng bản cài đặt và trong màn hình **Trợ giúp > Giấy phép mã nguồn mở**.
