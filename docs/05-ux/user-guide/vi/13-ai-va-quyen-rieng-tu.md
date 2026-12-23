---
title: AI và quyền riêng tư
order: 13
keywords: [ai, model, gpu, cpu, offline, quyền riêng tư, giấy phép]
---
# AI & quyền riêng tư

## Mô hình AI {#mo-hinh-ai}
AI trong LiteRAW Studio chạy hoàn toàn trên máy của bạn. Model là tệp trọng số đã được huấn luyện sẵn, dùng để nhận diện chủ thể, bầu trời, da, tóc và khử nhiễu.
Ảnh của bạn không được gửi lên mạng để xử lý AI.

## Tải model {#tai-mo-hinh}
Lần đầu dùng một tính năng AI, ứng dụng sẽ hỏi có tải model không. Hộp thoại cho biết dung lượng và giấy phép.
1. Bấm **Tải về** và chờ thanh tiến trình.
2. Model được kiểm tra toàn vẹn trước khi dùng. Nếu lỗi, hãy tải lại.
**Lưu ý:** sau khi tải xong, các tính năng AI dùng được cả khi không có mạng.

## Chế độ ngoại tuyến {#che-do-ngoai-tuyen}
Bật **Chế độ ngoại tuyến** trong Cài đặt để ứng dụng không gọi mạng, kể cả khi tải model.
1. Trên máy khác có mạng, tải gói model offline.
2. Trong hộp thoại tải model hoặc **Quản lý model AI**, bấm **Nhập từ gói offline**.
**Lưu ý:** tính năng cần model chưa có sẽ báo lỗi thay vì tự tải.

## Chọn GPU cho AI {#chon-gpu-cho-ai}
Mặc định **Thiết bị AI** là Tự động, và thường là lựa chọn tốt nhất.
- Chọn **CPU** khi driver GPU lỗi hoặc máy quá nóng. CPU chậm hơn nhưng vẫn cho kết quả tương tự.
- Bật **Dùng FP32** nếu cần so sánh chính xác tuyệt đối. Cách này chậm hơn và tốn VRAM gấp đôi.

**Khi thấy "AI đang chạy bằng CPU":** GPU gặp lỗi nên ứng dụng chuyển sang CPU. Ảnh vẫn xử lý bình thường, chỉ chậm hơn. Cập nhật driver GPU rồi khởi động lại ứng dụng để thử lại.

## Giấy phép model {#giay-phep-mo-hinh}
Mỗi model có giấy phép riêng cho mã, trọng số và dữ liệu huấn luyện. Xem chi tiết và ghi công trong mục **Giới thiệu > Model AI & giấy phép**.
