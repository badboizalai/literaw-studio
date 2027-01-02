---
title: Retouch da
order: 6
keywords: [làm mịn da, mụn, nếp nhăn, quầng thâm, da trắng, dodge burn, heal, clone]
---
# Retouch da

## Xóa vật thể và khuyết điểm {#xoa-vat-the}
1. **Heal** (`H`): click lên mụn, bụi hoặc vết nhỏ. Nguồn mẫu được chọn tự động; dùng chọn nguồn thủ công nếu vùng lân cận không phù hợp.
2. **Clone** (`C`): Alt+click để lấy mẫu, rồi tô lên vùng đích. Chọn nguồn có độ sáng và kết cấu gần với vùng đích.
3. **Xóa vật thể cổ điển** (`R`): tô lên vật thể cần xóa. Chia vùng lớn thành nhiều lần nhỏ; nền phức tạp có thể lộ vết nối.
4. **Tự tìm khuyết điểm**: quét tìm khuyết điểm tạm thời trên vùng da mặt theo tương phản đa thang (mặc định độ nhạy 50), giữ sẵn nốt ruồi, sẹo và tàn nhang. Lớp phủ hiển thị hình theo trạng thái (tròn đặc = chọn, tròn rỗng = bỏ, tam giác = giữ mặc định). Dùng **Tab** để di chuyển giữa các đề xuất, **Space** để bật/tắt, rồi bấm **Áp dụng khuyết điểm** để ghi một bước Lịch sử và chỉnh **Cường độ xóa khuyết điểm** nếu cần.
Điều chỉnh kích thước cọ bằng `[` và `]`. Dùng độ mềm mép và độ mờ để hòa vùng sửa vào ảnh. Xem trước/sau bằng Backslash; dùng Undo để hoàn tác thao tác retouch.

## Phân tích khuôn mặt {#phan-tich-khuon-mat}

1. Trong **Retouch**, bấm **Phân tích khuôn mặt**.
2. Danh sách xếp khuôn mặt lớn nhất trước. Dùng **Tab** để chuyển giữa các khung mặt, rồi **Enter** để chọn. Nhãn bên cạnh cho biết mặt quá nhỏ hoặc nghiêng.
3. Bật **Hiện điểm mốc** hoặc nhấn **Shift+L** để kiểm tra đường viền và điểm mốc. Lớp phủ chỉ dùng để xem.

Phân tích khuôn mặt chạy trên máy bạn và không nhận dạng danh tính.

## Ảnh nhóm {#anh-nhom}

Với ảnh kỷ yếu hoặc tiệc cưới đông người, bật **Ảnh nhóm** trước khi bấm **Phân tích khuôn mặt**. Quét kỹ hơn có thể mất thêm thời gian. Tối đa 32 mặt lớn nhất có điểm mốc. Chọn mặt chính trước khi retouch.

## Khi không tìm thấy mặt {#khi-khong-tim-thay-mat}

Thử bật **Ảnh nhóm** nếu mặt nhỏ hoặc ở xa. Ánh sáng yếu, mặt nghiêng quá 60° hoặc bị che có thể làm phân tích bỏ sót khuôn mặt. Dùng cọ để tạo mặt nạ thủ công khi cần.

## Làm mịn da {#lam-min-da}

Trong **Retouch > Da**, bấm **Phân tích khuôn mặt**. Chọn một mặt để áp mức cho mặt đó. Khi chưa chọn, mức tự động áp cho các mặt đủ điều kiện.

| Mức | Chế độ | Mức độ | Giữ kết cấu | D&B |
|---|---|---:|---:|---:|
| Nhẹ | High-pass | 20 | 85 | 0 |
| Vừa | High-pass | 35 | 70 | 30 |
| Cao (ảnh viện) | Tách tần số | 50 | 55 | 50 |

Mức độ tự động có thể thấp hơn theo profile. **Tắt mức tự động** chỉ gỡ các lớp tự động trong vùng chọn. Bạn có thể tắt và bật lại lớp đang chỉnh bằng **Bật lớp làm mịn**.

- **High-pass** làm dịu loang nhỏ và giữ lỗ chân lông. Thử mức độ 20–40.
- **Tách tần số** cho phép chỉnh riêng dải thấp (loang lớn) và dải cao (loang nhỏ). Bán kính tách chạy từ 0,5 đến 2,0.
- **Xám trung tính** cân bằng vùng sáng tối cục bộ bằng D&B. Chỉnh quy mô, tỷ trọng làm tối và giữ khối theo ảnh.

Dùng **Trước/Sau** để chia ảnh, hoặc giữ phím Backslash để xem tạm ảnh trước retouch. Với slider phần trăm, mũi tên đổi 1 điểm và Shift+mũi tên đổi 10 điểm. Mặt quá nhỏ hoặc mặt nạ da chưa đủ tin cậy sẽ được thông báo nếu bị bỏ qua. Nếu mở ảnh đã lưu chế độ AI mịn da, vùng xem dùng Tách tần số thay thế.

## Giữ kết cấu {#giu-ket-cau}

TRS là tỷ lệ chi tiết kết cấu ở vùng má sau và trước khi chỉnh. Tỷ lệ 1,00 biểu thị giữ nguyên kết cấu đo được. Khi lỗ chân lông mờ đi ở mức zoom 100%, tăng **Giữ kết cấu da** hoặc hạ **Mức độ làm mịn**. Xem lại toàn ảnh để kiểm tra vùng sửa hòa với phần còn lại.

## Dodge & Burn {#dodge-burn}

Chọn **Cọ làm sáng** hoặc **Cọ làm tối** rồi tô trên ảnh. Bắt đầu ở lưu lượng 2% (khoảng điều chỉnh 0,5–10%). Cọ mặc định chỉ tác động lên vùng da. Mỗi nét là một bước **Ctrl+Z**. Nhấn **Esc** khi ảnh có tiêu điểm để rời cọ.

## Lớp quan sát {#lop-quan-sat}

Bật **Lớp quan sát D&B** để xem biến thiên sáng tối trên nền xám. Khi nút có tiêu điểm, dùng **Space** hoặc **Enter** để bật và tắt. Trạng thái hiển thị dưới các nút. Lớp quan sát chỉ dùng trong vùng xem, không đổi lịch sử chỉnh sửa và không xuất ra ảnh.

## Da nâng cao {#da-nang-cao}
**Xóa mụn & Che khuyết điểm**: Xóa mụn (độ nhạy 50) rồi dùng Che khuyết điểm (60–90) cho vết thâm. Để lại chút vết cho tự nhiên.
**Xóa nếp nhăn**: Lượng 30–50, không xóa hẳn.
**Quầng thâm mắt**: chỉnh **Mức giảm quầng thâm** (thường dùng 30–50) để nâng sáng có trần và hồi sắc theo màu má cùng khuôn mặt mà vẫn giữ kết cấu da. Nếu cả hai má không đủ tham chiếu, lớp sẽ tự bỏ qua.
**Đều màu da**: Lượng 40–70 xử lý loang đỏ/vàng, mặt và cổ khác màu.
**Da trắng**:
- *Da trắng lạnh* (kiểu Douyin): Lượng 20–40 – dễ xám xanh.
- *Da trắng ấm* (kiểu Hàn): Lượng 20–40 – giữ hồng đào.

## Lỗi thường gặp {#loi-thuong-gap}
- **Da nhựa**: hạ Mức độ, tăng Giữ kết cấu; thông báo cảnh báo sẽ hiện.
- **Da khác màu cổ**: dùng Đều màu da hoặc mask kéo xuống cổ.
- **Ám xanh khi trắng da**: giảm Da trắng lạnh, dùng Da trắng ấm.
- **Mất nốt ruồi**: bỏ chọn trong danh sách Tự tìm khuyết điểm.
