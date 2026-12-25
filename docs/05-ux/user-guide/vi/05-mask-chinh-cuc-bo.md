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
1. Bấm **Mask > Chọn chủ thể**. Chờ 1–2 giây.
2. Nếu thiếu/thừa, dùng **Thêm** (cọ) hoặc **Trừ** (giữ Alt).
3. Chỉnh các thanh (Phơi sáng, Kết cấu...) chỉ ảnh hưởng vùng mask. Bấm `O` để xem lớp phủ đỏ.
4. Muốn chỉnh nền: bấm **Đảo ngược** hoặc **Chọn nền (AI)**.
**Lưu ý:** tóc rối, ảnh đông người có thể sai mép; kiểm tra ở 100%.

## Công thức mask {#cong-thuc-mask}
> **Làm sáng mặt:** Mask hình tròn trên mặt, Độ mềm 80, Phơi sáng +0.3, Vùng tối +15.
> **Trời sâu hơn:** Chọn bầu trời, Phơi sáng −0.5, Bão hòa +10, Khử mù +10. Bật cảnh báo cháy.
> **Tối nền cho chủ thể nổi:** Chọn nền, Phơi sáng −0.4, giảm Độ rõ −5.
> **Da mịn tự nhiên bằng mask:** Mask da (AI), Kết cấu −15, Độ rõ −10; loại mắt, môi bằng Trừ.
> **Dịu vùng sáng:** Mask theo độ sáng (Lights 2–3), Vùng sáng −30.

## Mask theo độ sáng (zones) {#mask-theo-do-sang}
- Bật xem trước vùng sáng để thấy rõ vùng nào được chọn.
- Dùng **Độ mượt** 20–40 để tránh viền răng cưa.

## Lỗi thường gặp {#loi-thuong-gap}
- Chỉnh lan sang vùng khác: tăng độ chính xác, giảm Độ mềm, thêm Trừ.
- Quên Đảo ngược: kiểm tra bằng lớp phủ đỏ (`O`).
- Quá nhiều mask làm app chậm: gộp bớt mask.
