---
id: CHG-0088
title: Đánh giá lại phép khử đỏ mạch mảnh trong SPEC-R03
spec: SPEC-R03
status: Approved
owner: Imaging Lead
---
# CHG-0088 — Giới hạn khử đỏ mạch mảnh

## Vấn đề

[SPEC-R03](../../features/SPEC-R03-skin-tone-unify/spec.md) yêu cầu mạch rộng `0,003·W_f` giảm đỏ ít nhất 50 % ở Amount 100 (AC-R03-04). Theo REQ-R03-05, phần giảm `a` trước khi kẹp ở nền tối đa bằng `0,85·(a_d − a_b)` khi các cổng và trọng số cùng bằng 1. Nhưng chi tiết `a_d` lấy từ Gaussian có `σ = 0,004·W_f`, lớn hơn bề rộng mạch.

Xét mạch thẳng rộng 3 px khi `W_f = 1000`, nằm trong vùng `s_f = 1`, với `a` tăng thêm 0,035 trên nền dao động từ 0,0499 đến 0,0501. Khi `ν` loại mạch khỏi nền, `a_b ≥ 0,0499`. Gaussian rời rạc ở `σ = 4 px` chỉ giữ tối đa 29,36 % biên độ mạch ở tâm. Ngay cả với trọng số lý tưởng, phần giảm `a` tối đa bằng `0,85·(0,035·0,29358 + 0,0002)`, tương đương **25,44 %** biên độ mạch ban đầu. Với `L = 0,67`, `b = 0,06`, đổi sang Lab D50 (MT-1) cho mức giảm tối đa **25,28 %** tại các giá trị nền được thử.

Phép thử tái hiện dùng Gaussian và phép đo màu của repo. Chạy `cargo test -p literaw-retouch --test tone_redness thin_vessel_detail_bounds_redness_reduction -- --nocapture`.

## Số đo SYN-TONE

Phép đo thăm dò dùng bản tính đối chiếu của REQ-R03-05 trong test, seed 2026, `keep_flush = 0`, opacity 100 % và `protect_weight` của P08. Tính `a*`-dư từ chênh lệch với pixel SYN-TONE đã trừ thành phần đỏ biết trước `red_a`, đo trong Lab D50 qua MT-1. Cột đỏ dùng các pixel có `red_a > 0`; cột mạch dùng riêng mask `vessel`. Các nhóm ghi theo L* danh định của fixture. Mọi số đo ΔL* và Δh dưới đây là ở Amount 100.

| W_f (px) | Nhóm L* | Giảm đỏ / mạch ở 50 | Giảm đỏ / mạch ở 100 | ΔL* tối đa vùng đỏ | Δh trung bình da |
|---:|---:|---:|---:|---:|---:|
| 96 | 75 | 33,94 % / 31,24 % | 67,87 % / 62,46 % | 0,7300 | 0,8843° |
| 96 | 62 | 35,57 % / 33,21 % | 71,29 % / 66,58 % | 0,8235 | 0,8047° |
| 96 | 48 | 34,30 % / 31,01 % | 69,03 % / 62,43 % | 0,4571 | 0,8146° |
| 96 | 32 | 26,44 % / 20,26 % | 53,35 % / 40,90 % | 0,1747 | 1,0133° |
| 512 | 62 | 33,72 % / 12,26 % | 67,04 % / 24,53 % | 0,5765 | 0,7637° |

Mạch ở `W_f = 96` được raster ít nhất 1 px trong fixture, nên phép thử ở cỡ này có thể cho mức giảm cao hơn cỡ mà bề rộng mạch và bán kính lọc được lấy mẫu đầy đủ. Ở `W_f = 512`, mức giảm đỏ chung của nhóm L* 62 vẫn đạt 67,04 % nhưng riêng mạch chỉ đạt 24,53 %. Ảnh G3 chờ BLK-002.

ΔL* tối đa cũng vượt 0,5 ở ba trong năm hàng (0,7300; 0,8235; 0,5765), dù L Oklab được giữ nguyên: đổi `a`, `b` ở L Oklab cố định vẫn làm L* Lab D50 thay đổi. REQ-R03-12 chưa nói rõ ngưỡng 0,5 áp cho giá trị tối đa hay trung bình; phép đo này chưa tính trung bình.

## Đề xuất chờ duyệt

Đề nghị Imaging đo một nhánh lấy biên độ riêng cho mạch mảnh, dùng cùng nền, cổng hue, `keep_flush` và P08. Đánh giá nhánh này với ngưỡng 50 % trên SYN-TONE ở nhiều tỉ lệ, rồi đo lại ΔL* và hue trên G3. Đo chênh lệch Monk trên bộ ảnh có đủ mẫu theo giao thức của SPEC-R01. Dùng kết quả để chốt công thức và điều kiện kiểm trong AC-R03-04 trước khi tiếp tục T-R03-06. Đồng thời chốt cách tính ΔL* (tối đa hay trung bình vùng đỏ).

## Quyết định (Tech Lead, 2026-12-30)

1. **Giữ nguyên** AC-R03-04 và khoảng 50–90 % của REQ-R03-12. Không hạ ngưỡng.
2. REQ-R03-05 (2) thêm một chi tiết hẹp: `(a_v, b_v) = NG_{0,001·W_f}(a, b; s_f)`. Tại mỗi pixel, `(a_d, b_d)` là cặp có `a` lớn hơn giữa mức `0,004·W_f` và mức `0,001·W_f`. Các bước (3)–(5) không đổi. Ước lượng cho mạch rộng `3σ`: Gaussian giữ khoảng 87 % biên độ, nhân 0,85 còn khoảng 74 % khi trọng số lý tưởng. Số đo thật quyết định, không phải ước lượng này.
3. ΔL* ≤ 0,5 là giá trị **tối đa** trên vùng đỏ, tính bằng L* Lab D50. Sau khi đổi `(a, b)`, nhân RGB tuyến tính với `Y_trước/Y_sau` để giữ nguyên độ chói. Câu "L không đổi" trong REQ-R03-05 (5) được hiểu là L* Lab D50, không phải L Oklab. Pixel có ω = 0 không qua bước này và vẫn bit-identical.
4. Đo mạch ở `W_f ≥ 512`. Fixture ở `W_f = 96` vẽ mạch rộng ít nhất 1 px nên cho số cao hơn thật.
5. Nếu số đo vẫn dưới 50 %, ghi rõ là chưa đạt kèm số theo từng nhóm L*, không đổi ngưỡng. G3 và đo chênh lệch theo tông da vẫn chờ BLK-002.
