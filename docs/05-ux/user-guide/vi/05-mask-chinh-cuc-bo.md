---
title: Mask và chỉnh cục bộ
order: 5
keywords: [mask, chủ thể, bầu trời, gradient, cọ, luminosity]
---
# Mask & chỉnh cục bộ

## Các loại mask {#cac-loai-mask}
| Mask | Phím | Dùng khi |
|---|---|---|
| Cọ | K | Vùng bất kỳ: mặt, tay, nền nhỏ |
| Đường thẳng | M | Trời, nền phía dưới, ánh sáng cửa sổ |
| Hình tròn | Shift+M | Làm sáng mặt, vignette thủ công |
| Chủ thể (AI) | — | Tách người/vật chính |
| Bầu trời (AI) | — | Chỉnh trời |
| Nền (AI) | — | Làm tối/mờ nền |
| Da / Tóc (AI) | — | Retouch da, làm tóc bóng |
| Theo độ sáng / màu | — | Chọn vùng sáng/màu cụ thể |
Mỗi mask có **Độ mềm**, **Mật độ**, nút **Thêm/Trừ**, **Đảo ngược** (Ctrl+I).

## Mask AI nhanh {#mask-ai}
LiteRAW hỗ trợ bốn nút tạo mask nhanh ngay trên máy (không gửi ảnh ra mạng):
- **Chọn chủ thể (AI):** ưu tiên tách người chính bằng mô hình AI; nếu ảnh không có người, dùng thuật toán độ nét/tương phản cổ điển và gắn nhãn **Gợi ý** (chỉ áp khi bạn chủ động bấm).
- **Chọn bầu trời:** dùng thuật toán cổ điển cục bộ theo biên trời, màu Oklab và kết cấu, hoạt động ngay cả khi mô hình tách người chưa khả dụng.
- **Chọn nền (AI):** đảo mask chủ thể để chỉnh phần nền; kế thừa nhãn **Gợi ý** khi ảnh không có người.
- **Chọn mọi người (AI):** tách toàn bộ người trong ảnh vào một mask chung (chỉ mở khi mô hình tách người đã qua duyệt khả dụng).

1. Bấm nút mask mong muốn trong panel **Mask** và chờ trạng thái hoàn tất.
2. Nếu thiếu hoặc thừa vùng chọn, dùng **Thêm** (cọ) hoặc **Trừ** (giữ Alt) để tinh chỉnh mép.
3. Chỉnh các thanh (Phơi sáng, Kết cấu...) chỉ ảnh hưởng vùng mask. Bấm `O` để xem lớp phủ đỏ.
**Lưu ý:** cảnh đêm, sương mù, tán cây dày, tóc rối hoặc ảnh đông người có thể cần tinh chỉnh thêm ở 100%.

## Vòng đời và tạo lại mask AI {#mask-ai-tao-lai}
- File sidecar `.literaw.json` chỉ lưu tham chiếu mask AI (không lưu ảnh mask lớn); dữ liệu mask được đệm cục bộ trên máy.
- Khi mở lại ảnh mà bộ đệm trống hoặc phiên bản thuật toán/mô hình đã cập nhật, ứng dụng tự tính lại ở nền và **giữ nguyên** mọi nét cọ, tinh chỉnh biên và thanh kéo của bạn; thông báo cập nhật chỉ hiện một lần.
- Nếu bạn hủy khi đang tạo mask mới, không có mask rỗng nào được ghi vào ảnh hay Lịch sử. Nếu mô hình tách người chưa khả dụng, **Chọn bầu trời** vẫn hoạt động bình thường.

## Mask bộ phận người {#mask-bo-phan-nguoi}
Trên ảnh chân dung, AI tách riêng từng bộ phận để chỉnh cục bộ mà không ảnh hưởng các vùng lân cận (ví dụ làm mịn da mặt nhưng luôn bảo vệ mắt, lông mày, môi và tóc):

| Lớp | Dùng khi | Cấp hỗ trợ |
|---|---|---|
| Da mặt (`face_skin`) | Làm mịn, đều màu da mặt (tự trừ mắt/mày/môi/tóc) | Đầy đủ, Rút gọn, Cơ bản |
| Da thân (`body_skin`) | Đồng đều màu da cổ, vai, tay với da mặt | Đầy đủ, Rút gọn |
| Toàn bộ da (`skin_all`) | Chỉnh chung da mặt và da thân | Đầy đủ, Rút gọn, Cơ bản |
| Tóc (`hair`) | Tăng độ bóng, làm đậm hoặc khử ánh vàng trên tóc | Đầy đủ |
| Quần áo (`clothes`) | Đổi độ sáng/bão hòa trang phục mà không lệch màu da | Đầy đủ |
| Mắt (`eyes`) & Mống mắt (`iris`) | Tăng sắc nét mắt, làm trong mống mắt | Đầy đủ, Rút gọn, Cơ bản |
| Lông mày (`brows`) | Làm đậm hoặc gọn nét lông mày | Đầy đủ, Rút gọn, Cơ bản |
| Môi (`lips`) & Răng (`teeth`) | Tô màu môi, giảm bóng môi hoặc làm trắng răng nhẹ | Đầy đủ, Rút gọn, Cơ bản |
| Vùng dưới mắt (`under_eye`) | Giảm quầng thâm nhẹ nhàng với biên chuyển mềm | Đầy đủ, Rút gọn, Cơ bản |

> **Ví dụ ảnh tổng hợp:** Với ảnh chân dung thử nghiệm, chọn **Da mặt** để giảm Kết cấu −12 mà mắt và môi vẫn giữ nguyên độ nét; sau đó tạo mask **Môi** riêng để tăng Bão hòa +8.

## Khi mask chưa chính xác {#khi-mask-chua-chinh-xac}
Khi khuôn mặt bị che một phần (tay, khẩu trang, kính dày), nghiêng mạnh hoặc chụp trong điều kiện thiếu sáng, ứng dụng gắn nhãn **Độ tin cậy thấp** cho lớp mask liên quan:
- Các thao tác tự động sẽ **không tự áp dụng** lên lớp có độ tin cậy thấp để tránh lem sang vùng khác.
- Bấm `O` để bật lớp phủ kiểm tra biên ở 100%, rồi dùng **Thêm** (cọ) hoặc **Trừ** (cọ mềm) để tinh chỉnh lại mép trước khi kéo thanh chỉnh sửa.

## Chế độ cơ bản & cấp năng lực AI {#che-do-co-ban}
Số lớp mask bộ phận người khả dụng phụ thuộc vào các mô hình AI đã được cài đặt và cấp phép trên máy:
- **Đầy đủ:** có đủ tất cả lớp bộ phận người, bao gồm Tóc và Quần áo.
- **Rút gọn:** có Da mặt, Da thân, Toàn bộ da và các bộ phận khuôn mặt; **chưa tách được Tóc và Quần áo** (hiển thị trạng thái bị tắt kèm lý do).
- **Cơ bản:** dùng mốc khuôn mặt kết hợp mô hình màu da lấy mẫu trực tiếp từ chính khuôn mặt; chỉ hỗ trợ Da mặt và bộ phận khuôn mặt, chưa có Da thân, Tóc và Quần áo.
- **Chưa khả dụng:** không có mô hình phân tách và không phát hiện được khuôn mặt.

Xem thêm cách hoạt động ngoại tuyến và danh sách mô hình tại [Mô hình AI](13-ai-va-quyen-rieng-tu.md#mo-hinh-ai).

## Công thức mask {#cong-thuc-mask}
Một mask gồm thành phần gốc và tối đa 15 thành phần kết hợp theo thứ tự từ trên xuống:
- **Thêm (`a + b − a·b`):** gộp hai vùng chọn; hai nét mềm chồng lên nhau sẽ cộng dồn độ phủ.
- **Trừ (`a · (1 − b)`):** khoét bỏ phần thừa khỏi mask (ví dụ trừ mắt, môi khỏi mask da).
- **Giao (`a · b`):** chỉ giữ phần trùng nhau giữa hai thành phần (ví dụ chủ thể ∩ vùng sáng để chỉ chỉnh phần sáng trên người).

> **Làm sáng mặt:** Mask hình tròn trên mặt, Độ mềm 80, Phơi sáng +0.3, Vùng tối +15.
> **Trời sâu hơn:** Chọn bầu trời, Phơi sáng −0.5, Bão hòa +10, Khử mù +10. Bật cảnh báo cháy.
> **Tối nền cho chủ thể nổi:** Chọn nền, Phơi sáng −0.4, giảm Độ rõ −5.
> **Da mịn tự nhiên bằng mask:** Mask da (AI), Kết cấu −15, Độ rõ −10; loại mắt, môi bằng Trừ.
> **Dịu vùng sáng:** Mask theo độ sáng (Lights 2–3), Vùng sáng −30.

## Mask theo độ sáng (zones) {#mask-theo-do-sang}
- Ảnh được chia thành 4 vùng tối (**Darks 1–4**), 4 vùng sáng (**Lights 1–4**) và vùng trung tính (**Midtones**) để chọn nhanh chỉ bằng một chạm.
- Bật xem trước vùng sáng để thấy rõ vùng nào được chọn.
- Dùng **Độ mượt** 20–40 để tránh viền răng cưa.

## Gộp nét cọ {#gop-net}
Mỗi nét cọ được lưu dạng vector để giữ sắc nét ở mọi độ phân giải. Khi vẽ quá nhiều nét trên một ảnh, tệp sidecar sẽ lớn dần:
- Ở **1,5 MiB**, ứng dụng hiện cảnh báo ngân sách nét; ở **2 MiB**, không thể thêm nét mới cho tới khi gộp bớt.
- Bấm **Gộp nét** để nén các nét cọ hiện có thành một lớp raster gọn (tối đa 2 048 px cạnh dài).
- Thao tác **hoàn tác được** trong 1 bước Lịch sử, và mọi nét vẽ thêm sau khi gộp vẫn là vector độc lập độ phân giải.

## Lỗi thường gặp {#loi-thuong-gap}
- Chỉnh lan sang vùng khác: tăng độ chính xác, giảm Độ mềm, thêm Trừ.
- Quên Đảo ngược: kiểm tra bằng lớp phủ đỏ (`O`).
- Quá nhiều mask làm app chậm: gộp bớt mask.
