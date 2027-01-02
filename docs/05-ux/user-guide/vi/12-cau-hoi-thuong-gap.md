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

## Kiểm tra chữ ký và cảnh báo SmartScreen {#smartscreen}

Mọi bản LiteRAW Studio gửi cho người dùng, kể cả beta kín, đều phải có chữ ký số. Trước khi mở bộ cài, bấm chuột phải vào tệp, chọn **Properties → Digital Signatures** và xem thông tin chi tiết để xác nhận chữ ký hợp lệ và đúng nhà phát hành đã công bố. Nếu kênh phát hành cung cấp mã SHA-256, hãy đối chiếu với mã của tệp đã tải.

Nếu SmartScreen cảnh báo, chữ ký thiếu hoặc không hợp lệ, hoặc mã SHA-256 không khớp, hãy dừng cài đặt và liên hệ kênh hỗ trợ đã cung cấp bộ cài.

## Bộ nhớ đệm {#bo-nho-dem}

Bộ nhớ đệm giữ ảnh thu nhỏ, kết quả AI và tệp tạm để ứng dụng mở lại dữ liệu nhanh hơn. Trong **Cài đặt > Bộ nhớ đệm & thư mục**, bạn có thể xem dung lượng, đặt giới hạn riêng cho ảnh thu nhỏ và kết quả AI, hoặc xóa từng loại hay toàn bộ. Ứng dụng sẽ tạo lại dữ liệu cần thiết; ảnh gốc, preset và dữ liệu chỉnh sửa không bị xóa.

Bạn cũng có thể chuyển thư mục cache sang một thư mục trống. LiteRAW sao chép và xác minh dữ liệu trước khi chuyển sang vị trí mới rồi mới xóa bản cũ. Thư mục model và preset cũng có thể chuyển theo cách này. Thư mục log chỉ hiển thị đường dẫn, không chỉnh sửa được trong phiên bản này.

## Thay thư viện LibRaw {#thay-thu-vien-libraw}
LiteRAW Studio liên kết động với **LibRaw** theo giấy phép **LGPL-2.1-only**. Bạn có quyền tự biên dịch phiên bản LibRaw tương thích ABI và thay thế tệp `libraw.dll` trong thư mục cài đặt ứng dụng. Mã nguồn tương ứng, cấu hình biên dịch và hướng dẫn chi tiết được đặt trong `licenses/LibRaw/` cùng bản cài đặt và trong màn hình **Trợ giúp > Giấy phép mã nguồn mở**.

## Quyền riêng tư {#quyen-rieng-tu}
Ảnh của bạn không bao giờ rời máy. Mọi tùy chọn báo cáo lỗi đều **tắt mặc định**. Bạn chỉ gửi báo cáo khi tự bật trong **Cài đặt > Quyền riêng tư** và bấm **Gửi** cho từng sự cố. Khi tắt lại hoặc bật chế độ ngoại tuyến (Air-gapped), ứng dụng dừng gửi ngay và không mở kết nối tới máy chủ báo lỗi.

Việc xử lý dữ liệu báo lỗi tuân theo Luật Bảo vệ dữ liệu cá nhân **91/2025/QH15** và Nghị định **356/2025/NĐ-CP**. Báo cáo lỗi (nếu bạn chọn gửi) được xử lý qua **Sentry**, có thể lưu ở máy chủ ngoài lãnh thổ Việt Nam và tự động xóa sau **90 ngày**.

## Dữ liệu gửi đi {#du-lieu-gui-di}
Mở **Cài đặt > Quyền riêng tư > Minh bạch dữ liệu** để xem chính xác từng byte JSON sẽ được gửi trước khi bấm Gửi (xem được ngay cả khi bạn chưa bật báo cáo lỗi):
- **Gửi khi bạn bật và bấm Gửi:** phiên bản app, hệ điều hành, CPU, mức RAM, tên GPU và driver, ngôn ngữ, mã lỗi, dấu vết ngăn xếp đã che và 50 dòng nhật ký đã che; tệp minidump chỉ kèm khi bạn tick riêng sau khi xem cảnh báo.
- **Tự gửi khi bạn bật:** trạng thái phiên trước (thoát bình thường hay bị lỗi) kèm phiên bản app, không có mã định danh.
- **Không bao giờ gửi:** ảnh, thumbnail, dữ liệu khuôn mặt, tên tệp, đường dẫn, GPS/EXIF, số serial, tên/email, mã license, giá trị chỉnh sửa hay tên preset của bạn.

## Xóa dữ liệu của tôi {#xoa-du-lieu}
Trong **Cài đặt > Quyền riêng tư**, bấm **Xóa dữ liệu của tôi** để xóa toàn bộ báo cáo lỗi cục bộ (JSON và minidump) trên máy mà không thay đổi lựa chọn đồng ý của bạn. Màn hình cũng hiển thị danh sách mã sự kiện (`event_id`) đã gửi cùng thông tin liên hệ để bạn yêu cầu xóa trên máy chủ nếu cần.
