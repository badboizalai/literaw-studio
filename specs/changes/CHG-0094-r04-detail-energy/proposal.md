---
id: CHG-0094
title: Tiêu chí năng lượng tần cao của detail mắt trong AC-R04-06
spec: SPEC-R04
status: Approved
owner: Imaging Lead
---
# CHG-0094 — AC-R04-06: mức tăng năng lượng tần cao

## Vấn đề
AC-R04-06 yêu cầu `detail` = 100 tăng năng lượng tần cao dải mắt 40–80 % trên SYN-EYE có mi. Spec không định nghĩa phép đo, IOD, độ rộng mi hay độ mờ quang học. Với công thức §3.4 giữ nguyên, mức tăng phụ thuộc cả ba yếu tố và ra ngoài khoảng ở các cỡ mặt thực tế.

## Số đo
CPU tham chiếu của T-R04-03. Mi dọc L 0,25 trên da L 0,62, chu kỳ 4 lần độ rộng, phủ pixel theo diện tích rồi làm mờ Gauss σ (quang học). Phép đo: tổng bình phương Laplacian 4 lân cận của L trên vùng mi, sau/trước − 1. Chạy lại:
`cargo test -p literaw-retouch --test feature_eye eye_detail_meets_chg_0094_lash_energy_limits -- --nocapture`

| IOD (px) | σ mờ (px) | mi 1 px | mi 2 px | mi 4 px | mi 8 px |
|---:|---:|---:|---:|---:|---:|
| 80 | 0,5 | +38 % | +45 % | +101 % | +101 % |
| 80 | 1,0 | +10 % | +22 % | +30 % | +40 % |
| 200 | 0,5 | +52 % | +55 % | +122 % | +122 % |
| 200 | 1,0 | +15 % | +35 % | +154 % | +177 % |
| 400 | 0,5 | +49 % | +51 % | +123 % | +123 % |
| 400 | 1,0 | +20 % | +31 % | +351 % | +282 % |
| 800 | 0,5 | +46 % | +46 % | +115 % | +122 % |
| 800 | 1,0 | +23 % | +36 % | +284 % | +420 % |

Với IOD ≈ 63 mm ngoài thực tế, sợi mi 0,1 mm ≈ 0,0016·IOD và cụm mi 0,25–0,6 mm ≈ 0,004–0,01·IOD.

## Đề xuất ban đầu
Thay mệnh đề "năng lượng tần cao dải mắt tăng 40–80 %" bằng: "tổng bình phương Laplacian của L trên vùng mi tăng ít nhất 10 % với IOD 80–800 px, mi 1–8 px, σ mờ 0,5–1 px". Giữ nguyên overshoot ≤ 0,005 L (chặn halo) và ngoài dải mắt không đổi.

Phương án khác:
- Giữ khoảng 40–80 % và đổi §3.4 (hệ số hoặc σ theo độ rộng mi). Cần thiết kế và đo lại, chưa có công thức nào được chứng minh đạt.
- Giữ khoảng 40–80 % chỉ tại một cấu hình cố định. Không khuyến nghị: chọn cấu hình để đạt là chỉnh fixture theo kết quả.

## Ảnh hưởng
AC-R04-06, TC-UNIT-EYE-005, TC-GOLD-EYE-001. Phương án đề xuất không đổi mã sản phẩm.

## Quyết định
Tech Lead duyệt CHG-0094 ngày 2026-12-30 với hai ngưỡng, được chọn sau khi xem bảng số đo trên. Quyết định giữ nguyên mã sản phẩm.

- **Phép đo:** như mục Số đo — tổng bình phương Laplacian 4 lân cận của `L` trên vùng mi, tính `sau/trước − 1` ở `detail = 100`.
- **Mi phân giải rõ (`mi ≥ 2 px`, độ mờ quang học `σ ≤ 0,5 px`), `IOD 80–800 px`:** tăng ít nhất **+40 %** (giữ nguyên cận dưới ban đầu).
- **Mi mảnh hơn hoặc mờ hơn (`mi 1 px`, hoặc `0,5 < σ ≤ 1 px`), `IOD 80–800 px`:** tăng ít nhất **+10 %**; bộ lọc không thể phục hồi chi tiết mà ảnh đầu vào không giữ được.
- **Bỏ cận trên 80 %:** halo được giới hạn bởi `overshoot ≤ 0,005 L` so với `min/max 5×5` (giữ nguyên) và mọi pixel ngoài dải mắt không đổi. `TC-GOLD-EYE-001` vẫn phải có kiểm tra trực quan chống làm nét quá tay ở `IOD 400–800 px`.
- **Áp dụng:** cập nhật `AC-R04-06`, hợp đồng `feature-color-math.md` §3.4, `TC-UNIT-EYE-005` (chuyển bài đo bảng IOD/mi/σ thành test thường kiểm tra các ngưỡng trên) và `verification.md`.
