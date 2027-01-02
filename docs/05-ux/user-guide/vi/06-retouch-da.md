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

## Đều màu da {#deu-mau-da}

**Đều màu da** giảm loang đỏ–vàng và cân bằng sắc độ giữa trán, má, mũi và cằm mà không làm phẳng khối sáng tối của khuôn mặt.

- **Mức đều màu da** (0–100): thường dùng 30–70.
- **Giữ ửng hồng** (0–100, mặc định 40): bảo toàn sắc ửng hồng tự nhiên trên vùng gò má.
- **Khớp da cổ và thân** (0–100, mặc định 0): dịch màu vùng cổ và phần thân gần cằm về gần màu da mặt, suy giảm dần theo khoảng cách. Nếu ảnh không có mặt nạ thân/cổ đáng tin cậy hoặc có nhiều khuôn mặt, hệ thống sẽ giữ nguyên vùng thân và hiển thị thông báo.

## Khử đỏ da {#khu-do}

**Khử đỏ da** giảm các mảng đỏ lan tỏa và mạch máu mảnh trên vùng da mặt trong khi giữ nguyên độ sáng và không chạm vào môi hay nền ảnh.

- **Mức khử đỏ da** (0–100): thường dùng 20–60. Giới hạn tự động giúp vùng da không bị xám.
- **Giữ ửng hồng (khử đỏ)** (0–100, mặc định 40): giữ lại sắc hồng hào tự nhiên trên gò má khi giảm đỏ ở các vùng khác.

## Tông da {#tong-da}

Phần **Tông da** mặc định ở **Giữ tông da gốc** và chỉ thay đổi khi bạn chủ động chọn. Mọi tông da đều là **lựa chọn thẩm mỹ** theo phong cách bộ ảnh, không phải thước đo sắc đẹp hay xếp hạng tông da. Các biến đổi chạy tương đối theo màu da gốc của từng người và luôn có trần an toàn về sắc độ, độ sáng và chênh lệch mặt–cổ. Chỉ các tông đã vượt qua kiểm định đa dạng tông da và đánh giá chất lượng mới được mở để chọn mới; ảnh đã lưu tông trước đó vẫn mở và chỉnh mức độ được bình thường.

| Tông da | Tên gốc tham chiếu | Hướng biến đổi tương đối |
|---|---|---|
| **Giữ tông da gốc** (`keep`) | — | Không đổi màu da (mặc định). |
| **Da sáng lạnh** (`cool_white`) | 冷白皮 / cool-fair | Nâng sáng nhẹ, sắc lạnh nhẹ, giảm nhẹ bão hòa. |
| **Da sáng ấm** (`warm_white`) | 暖白皮 / warm-fair | Nâng sáng nhẹ, sắc ấm hồng nhẹ, giảm rất nhẹ bão hòa. |
| **Da kem** (`cream`) | 奶油肌 / cream | Nâng sáng nhẹ, ấm nhẹ, giảm nhẹ bão hòa và làm dịu vùng sáng mạnh. |
| **Da mật ong** (`honey`) | 蜜糖肌 / honey | Không làm sáng da, sắc ấm và tăng nhẹ độ bão hòa. |

Dùng phím mũi tên trong nhóm chọn tông da, **Mức tông da** (0–100) để điều chỉnh cường độ và **Phạm vi tông da** (**Mặt và cổ/thân** hoặc **Chỉ da mặt**) để giữ màu cổ đồng nhất với mặt.

## Da nâng cao {#da-nang-cao}
**Xóa mụn & Che khuyết điểm**: Xóa mụn (độ nhạy 50) rồi dùng Che khuyết điểm (60–90) cho vết thâm. Để lại chút vết cho tự nhiên.
**Xóa nếp nhăn**: Lượng 30–50, không xóa hẳn.
**Quầng thâm mắt**: chỉnh **Mức giảm quầng thâm** (thường dùng 30–50) để nâng sáng có trần và hồi sắc theo màu má cùng khuôn mặt mà vẫn giữ kết cấu da. Nếu cả hai má không đủ tham chiếu, lớp sẽ tự bỏ qua.

## Lỗi thường gặp {#loi-thuong-gap}
- **Da nhựa**: hạ Mức độ, tăng Giữ kết cấu; thông báo cảnh báo sẽ hiện.
- **Da khác màu cổ**: dùng **Khớp da cổ và thân** trong Đều màu da hoặc giữ phạm vi **Mặt và cổ/thân** ở Tông da.
- **Ám lạnh khi nâng sáng da**: giảm **Mức tông da** hoặc quay về **Giữ tông da gốc**.
- **Mất nốt ruồi**: bỏ chọn trong danh sách Tự tìm khuyết điểm.
