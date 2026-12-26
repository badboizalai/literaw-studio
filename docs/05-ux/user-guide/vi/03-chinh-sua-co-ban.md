---
title: Chỉnh sửa cơ bản
order: 3
keywords: [phơi sáng, cân bằng trắng, tương phản, vùng sáng, vùng tối, độ rõ, profile, lut, crop]
---
# Chỉnh sửa cơ bản

## Chọn chế độ sử dụng {#che-do-su-dung}
Ở đầu bảng bên phải có ba chế độ: **Một chạm**, **Cơ bản**, **Chuyên sâu**. Bắt đầu bằng Một chạm/Cơ bản; dùng Chuyên sâu khi cần mở đường cong, HSL, mask nâng cao. Chỉnh sửa luôn được giữ khi đổi chế độ.

## Profile và LUT {#profile-va-lut}
1. Với ảnh RAW, chọn **Hồ sơ máy ảnh** trước khi chỉnh các thanh khác:
   - **Trung tính VN** (`vn_neutral`): mặc định cho chân dung, giữ tông da tự nhiên và cân bằng màu chính xác.
   - **Chân dung dịu VN** (`vn_portrait_soft`): chuyển sắc da mềm hơn, dịu vùng sáng gắt.
   - **Ma trận máy ảnh** (`camera_matrix`): dùng trực tiếp ma trận hiệu chuẩn DNG của thân máy, không áp LUT.
2. Kéo **Cường độ hồ sơ** (0–200%) để giảm nhẹ hoặc tăng độ rõ của hồ sơ đang chọn.
3. Muốn thêm look: chọn **LUT** (.cube) rồi kéo **Mức độ LUT** 40–80%.
4. Làm bước này đầu tiên, vì đổi profile sau khi chỉnh nhiều sẽ làm lệch màu.

### Profile máy ảnh, DCP, màu trên màn hình wide-gamut {#profile-may-anh-dcp-wide-gamut}
- **Nhập DCP…**: cho phép nạp tệp DNG Camera Profile (`.dcp`) từ máy tính cho ảnh RAW. Chỉ sử dụng các tệp DCP bạn tự hiệu chuẩn hoặc có bản quyền hợp pháp; LiteRAW không kèm DCP của hãng thứ ba. Đường cong tông (`ProfileToneCurve`) bên trong DCP được bỏ qua để dùng bộ tái tạo tông (DRT) của LiteRAW, nên kết quả có thể khác nhẹ so với phần mềm khác.
- **Màu trên màn hình wide-gamut**: LiteRAW xử lý nội bộ trong không gian màu rộng tuyến tính (Rec.2020) và tự chuyển sang không gian hiển thị phù hợp (sRGB, Display P3 hoặc hồ sơ ICC màn hình). Khi xuất ảnh cho web/mạng xã hội hãy chọn **sRGB**; với màn hình/in ấn dải màu rộng có thể chọn **Display P3**, **AdobeRGB-compatible (1998)** hoặc **Rec.2020**.

## Cân bằng trắng {#can-bang-trang}
1. Chọn **Chế độ cân bằng trắng**:
   - **Theo máy (As Shot)**: dùng cân bằng trắng ghi trong ảnh RAW.
   - **Tự động (Auto)**: phân tích cảnh để đề xuất nhiệt độ màu và sắc độ.
   - **Tùy chỉnh (Custom)** hoặc **Preset WB**: chọn nhanh theo nguồn sáng (Ánh sáng ban ngày 5500 K, Trời nhiều mây 6500 K, Bóng râm 7500 K, Đèn sợi đốt 2850 K, Đèn huỳnh quang 3800 K, Đèn flash 5500 K).
2. Dùng công cụ **Ống hút cân bằng trắng** (giọt nước), bấm vào vùng trắng/xám trung tính chưa bị cháy sáng trong ảnh (bấm `Esc` để hủy).
3. Tinh chỉnh **Nhiệt độ màu** (2000–50000 K, thang mired mượt ở vùng 2000–12000 K): kéo sang vàng để ấm, sang xanh để lạnh.
4. **Sắc độ (Tint)** chỉ chỉnh nhẹ ±10.
> **Công thức – Da ấm tự nhiên:** Nhiệt độ +5, Sắc độ +4.

## Phơi sáng và tông {#phoi-sang-va-tone}
- **Phơi sáng (EV)** đặt độ sáng tổng thể tuyến tính trước khi nén tông.
- **Khôi phục vùng sáng (Highlight recovery)**: dùng cho ảnh RAW có kênh màu bị cháy:
  - **Tắt (Off)** / **Cắt cứng (Clip)**: giữ nguyên hoặc cắt tại ngưỡng trắng.
  - **Tái tạo đối xứng (Opposed)**: dùng các kênh chưa cháy để khôi phục màu và chi tiết vùng sáng gắt (trời, áo trắng), giảm viền hồng tím.
- **Phương pháp xử lý tông (Tone method)**: chọn cách áp dụng Vùng sáng/Vùng tối:
  - **Tự động (Auto)**: cân bằng tốc độ và chất lượng theo cấu hình máy.
  - **Bộ lọc dẫn hướng (Guided)**: nhanh, mượt, hạn chế quầng sáng (halo) quanh cạnh tương phản mạnh.
  - **LLF (Local Laplacian)**: bảo toàn chuyển sắc cục bộ tinh tế nhất, tốn thêm thời gian xử lý.
- **Tự động tông (Auto)**: đề xuất điểm xuất phát cho Phơi sáng và các thanh tông mà không kéo quá tay ảnh low-key cố ý.

## Tông: sáng – tối {#tong}
Làm theo thứ tự:
1. **Phơi sáng**: đặt độ sáng chung (da nhìn vừa mắt).
2. **Vùng sáng**: kéo xuống −20 đến −60 để lấy lại trời, áo trắng.
3. **Vùng tối**: kéo lên +20 đến +50 để thấy chi tiết mặt khi ngược sáng.
4. **Điểm trắng / Điểm đen**: đặt giới hạn sáng/tối nhất; bật cảnh báo (phím `J`) để không cháy.
5. **Tương phản**: tinh chỉnh cuối cùng.
6. **Kết cấu, Độ rõ, Khử mù, Độ rực, Bão hòa**: thêm chi tiết/màu. Chân dung: Kết cấu −10 đến −20, Độ rõ −5 đến −15.

> **Công thức – Tone kem sáng:** Phơi sáng +0.3, Tương phản −20, Vùng sáng −40, Vùng tối +25, Điểm trắng −10, Điểm đen +20, Độ rõ −10.
> (Điểm xuất phát, theo preset Tone kem trong research.) {recipe=cream_bright}

> **Công thức – Chân dung dịu sáng:** Phơi sáng +0.3, Tương phản −10, Vùng tối +25, Độ rõ −10.
> (Điểm xuất phát.) {recipe=portrait_soft_bright}

## Chi tiết và quang học {#chi-tiet-quang-hoc}
- **Kết cấu (Texture) & Độ rõ (Clarity)**: kiểm soát chi tiết nhỏ (vân da, vải) và tương phản cục bộ vùng giữa. Bật **Bảo vệ da khi tăng Kết cấu** để tự động giảm một nửa độ sần trên vùng da khi kéo dương Kết cấu/Độ rõ (không ảnh hưởng khi kéo âm để làm mịn).
- **Khử mù (Dehaze)**: giảm sương mù ngoài trời hoặc kéo âm tạo hiệu ứng mơ màng nhẹ.
- **Làm nét**: Lượng 40–60, Bán kính 1.0, Chi tiết 20, Che mặt nạ 50 (giữ Alt để xem vùng được nét).
- **Khử nhiễu**: Độ sáng 10–40; Màu 20–30; ISO rất cao dùng **Khử nhiễu AI** 30–60%.
- **Quang học**: bật *Hiệu chỉnh ống kính* và *Khử viền màu* (Tự động).

### Demosaic là gì, khi nào đổi {#demosaic}
Mỗi điểm ảnh trên cảm biến RAW chỉ ghi nhận một màu (Đỏ, Xanh lá hoặc Xanh dương). **Demosaic** (giải màu RAW) là bước dựng lại đủ 3 kênh màu cho từng điểm ảnh trước khi chỉnh sửa. Trong chế độ **Chuyên sâu**, mục **Thuật toán giải màu RAW** cho phép chọn:
- **Tự động (khuyên dùng)**: nhanh khi đang kéo thanh trượt, tự nâng lên chất lượng cao khi phóng to 100% và khi xuất ảnh.
- **RCD (Nhanh, cân bằng)**: mặc định tốt cho cảm biến Bayer (Sony, Canon, Nikon...), cân bằng tốc độ và độ nét, ít lỗi viền màu.
- **HQ (Chi tiết cao)**: tối ưu chi tiết siêu mịn cho cảm biến Bayer, giảm răng cưa và sọc màu trên vải dệt, kiến trúc (tên cũ `amaze` trong tệp chỉnh sửa cũ vẫn được tự động hiểu là `hq`).
- **Markesteijn 1 lượt / 3 lượt**: dành cho cảm biến **X-Trans (Fujifilm)**; bản **3 lượt** nét nhất trên tán lá, tóc và kiến trúc nhưng tốn thời gian xử lý hơn bản 1 lượt.

Chỉ cần đổi khỏi **Tự động** khi bạn kiểm tra ở mức 100% và thấy sọc màu giả trên vải, kiến trúc hoặc muốn ép thuật toán cố định cho ảnh in lớn.

## Crop & xoay thẳng {#crop}
1. Bấm biểu tượng **Crop** (hoặc phím Shift+C), chọn **Tỉ lệ khung** (4:5 cho Instagram, 3:2 gốc).
2. Dùng **Xoay thẳng**: kéo dọc đường chân trời.
3. Với ảnh kiến trúc, bấm **Tự cân dọc**.
Tránh cắt quá sát đầu hoặc chân người.

## Lỗi thường gặp {#loi-thuong-gap}
- Ảnh bị cháy: giảm Vùng sáng/Phơi sáng, kiểm tra cảnh báo.
- Da bị xám khi tăng Tương phản: thử Đường cong thay vì Tương phản.
- Ảnh phẳng sau khi kéo Vùng tối quá cao: hạ về +20 và nhấn nhẹ Tương phản.
