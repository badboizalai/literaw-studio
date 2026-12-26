---
title: Màu sắc
order: 4
keywords: [hsl, đường cong, color grading, tone, màu da, point color, chỉnh trực tiếp trên ảnh, xem vùng tác động]
---
# Màu sắc: Đường cong, HSL, Color grading

## Đường cong {#duong-cong}

[[try:edit.curve.point]]

1. Mở bảng **Đường cong**. Đường chéo là ảnh gốc.
2. Bấm vào đường để thêm điểm; kéo lên = sáng hơn, kéo xuống = tối hơn. Nhấp đúp điểm để xóa.
3. **Chữ S nhẹ**: kéo điểm phần sáng lên 3–5, phần tối xuống 3–5 để thêm tương phản.
4. **Nâng điểm đen (fade)**: kéo góc dưới trái lên 10–25 để có look phim.
5. Chỉnh từng kênh Đỏ/Xanh lá/Xanh dương để pha màu vào vùng sáng/tối (ví dụ nâng kênh Blue vùng tối cho tone Hàn).
6. **Thanh tham số**: Sáng, Sáng vừa, Tối vừa, Tối chỉnh từng vùng bằng thanh trượt; **Điểm chia vùng** đổi ranh giới giữa 4 vùng.
7. **Khóa đơn điệu** (bật mặc định): điểm không vượt điểm kề, tránh đảo tông. Tắt khi cần đường cong đảo có chủ đích. **Đặt lại kênh** xóa mọi điểm của kênh đang chọn.
> **Công thức – Look phim mờ:** nâng điểm đen +15; vùng sáng hạ nhẹ 250; kênh Blue vùng tối +5.

## HSL & Point Color {#hsl}
HSL cho phép chỉnh **Sắc (Hue)**, **Bão hòa**, **Độ sáng** riêng từng màu (Đỏ, Cam, Vàng, Xanh lá, Xanh ngọc, Xanh dương, Tím, Hồng tím). Dùng **Chỉnh trực tiếp trên ảnh** (TAT) để chọn kênh rồi kéo lên/xuống ngay trên vùng màu cần chỉnh — ứng dụng tự phân bổ thay đổi vào tối đa hai dải màu kề nhau (vùng xám trung tính không đổi).
**Chỉnh màu da (rất quan trọng với da người Việt):** da nằm chủ yếu ở **Cam** (và gần Đỏ/Vàng).
- Da xỉn/tối: Cam – Độ sáng +10 đến +25.
- Da ngả vàng: Vàng – Bão hòa −10 đến −30; Cam – Sắc −3.
- Da đỏ/ửng: Đỏ – Bão hòa −5 đến −15.
- Da cháy cam: Cam – Bão hòa −5 đến −20.
Muốn chỉnh riêng một màu (áo, môi): dùng **Chọn màu điểm** (Point Color), giữ Phạm vi nhỏ.
Bật **Bảo vệ da** khi áp preset mạnh.
> **Công thức – Da kem mịn:** Cam: Sắc 0, Bão hòa −15, Độ sáng +15; Vàng: Bão hòa −20.

## Color grading {#color-grading}
Thêm màu vào Vùng tối / Vùng giữa / Vùng sáng / Toàn ảnh bằng bánh xe màu. Bật **Xem vùng tác động** khi kéo **Hòa trộn** hoặc **Cân bằng** để thấy rõ ranh giới giữa ba vùng sáng.
1. **Vùng sáng**: Sắc 40–60 (vàng kem), Bão hòa 8–15 → tone kem ấm.
2. **Vùng tối**: Sắc 200–220 (xanh teal) 5–15 → look điện ảnh; Sắc 30 với Sat 10 → tone ấm.
3. **Hòa trộn** 50–70 để chuyển mượt; **Cân bằng** nghiêng về sáng (+) hay tối (−).
4. Vùng giữa ảnh hưởng da: giữ Sat ≤ 10.
5. **Điều khiển bàn phím**: khi chọn bánh xe màu, dùng `←`/`→` đổi Sắc 1°, `↑`/`↓` đổi Bão hòa 1 (giữ `Shift` để đi bước ×10), hoặc nhập trực tiếp giá trị số; bấm **Đặt lại bánh xe** (hoặc nhấp đúp tâm) để đưa về 0.
> **Công thức – Tone kem:** Vùng tối Sắc 30/Sat 10, Vùng sáng Sắc 50/Sat 12, Cân bằng 0.
> **Công thức – Tone Hàn (điểm xuất phát):** Nhiệt độ −3, Sắc độ +6, Phơi sáng +0.4, Tương phản −25, Vùng tối +35, nâng kênh Blue vùng sáng.

## Lỗi thường gặp {#loi-thuong-gap}
- Da bị ám xanh/tím: kiểm tra Color grading vùng giữa và LUT; bật Bảo vệ da.
- Màu "bệt": giảm Bão hòa, dùng Độ rực thay Bão hòa.
