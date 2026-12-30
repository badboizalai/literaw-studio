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
