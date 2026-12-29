---
id: CHG-0084
title: Điều kiện đo ngưỡng khớp màu mặt và cổ
spec: SPEC-R03
status: Draft
owner: Imaging Lead
---
# CHG-0084 — Điều kiện đo ngưỡng khớp màu mặt và cổ

## Vấn đề

[SPEC-R03](../../features/SPEC-R03-skin-tone-unify/spec.md) yêu cầu giảm chênh lệch màu mặt–cổ ít nhất 40 % ở `body_match = 100` (AC-R03-03). Theo REQ-R03-01/04, `v` và `w_b` đều thuộc [0, 1]. P08 có thể cho `w_b = 0` dù alpha thân bằng 1 và pixel nằm trong vùng chưa suy giảm. Cả ba kênh Oklab khi đó giữ nguyên ở mọi mức `body_match`.

Ví dụ, hai vùng mặt và cổ có mask hợp lệ với Lab D50 lần lượt là `(53,5; 0; 0)` và `(46,5; 0; 0)`. Độ sáng trung bình bằng 50 nên hệ số `S_L` của CIEDE2000 bằng 1 và ΔE00 đúng bằng 7. Màu trung tính có chroma bằng 0 sau khi P08 chuẩn hóa độ sáng, nên cổng chroma đặt `w_b = 0`. Ở 100, ΔE00 vẫn bằng 7. Điều kiện đầu vào của AC-R03-03 hiện chưa yêu cầu trọng số P08 đủ lớn để đạt ngưỡng.

## Số đo SYN-TONE

Dùng fixture khóa của T-R03-02, seed 2026, `W_f = 96`, `amount = 0` và opacity 100 %. Tính ΔE00 giữa hai màu Lab D50 trung bình trên pixel có alpha mặt và cổ bằng 1. Trọng số thân dùng `protect_weight` trên Rec.2020 tuyến tính đầu vào, với alpha đã loại vùng mặt và áp suy giảm từ cằm.

| Nhóm L* | ΔE00 ở 0 | ΔE00 ở 50 | ΔE00 ở 100 | Giảm ở 100 với P08 | Giảm ở 100 với alpha đối chứng |
|---|---:|---:|---:|---:|---:|
| 75 | 6,995 | 5,628 | 4,417 | 36,9 % | 54,5 % |
| 62 | 7,506 | 5,789 | 4,293 | 42,8 % | 58,7 % |
| 48 | 8,004 | 6,206 | 4,583 | 42,7 % | 60,7 % |
| 32 | 6,798 | 6,050 | 5,297 | 22,1 % | 51,4 % |

Chạy `cargo test -p literaw-retouch --test tone_even -- --nocapture` để lấy các số đo. TC-GOLD-SKIN-071 giữ phép kiểm ngưỡng hiện hành trong `body_match_with_protect_weight_reaches_the_target`. Chạy riêng bằng `cargo test -p literaw-retouch --test tone_even body_match_with_protect_weight_reaches_the_target -- --ignored --nocapture`. Lần chạy này thất bại ở nhóm L* 75 với ΔE00 4,417, trong khi ngưỡng là 4,197. Phép thử đối chứng dùng alpha để đo riêng tác động của cổng P08.

Với P08, ΔE00 giảm đơn điệu cả bốn nhóm. Mức đổi L Oklab của cổ tối đa 0,04 và vùng da tay xa hơn `4·face_h` giữ nguyên bit. Chênh mức giảm giữa các nhóm tổng hợp là 20,7 điểm phần trăm. Cần đánh giá trên ảnh G3 có quyền sử dụng (BLK-002) trước khi kết luận về công bằng trên ảnh thật.

## Đề xuất chờ duyệt

- Giữ REQ-R03-01/04, P08 và giới hạn `|ΔL| ≤ 0,04`. Bổ sung điều kiện đủ tác dụng của P08 vào vế giảm 40 % của AC-R03-03. Imaging và QA cần xác định điều kiện định lượng, tập ảnh đủ điều kiện và cách báo số mẫu bị loại trước khi sửa tiêu chí. Khi cổng P08 đóng hoàn toàn, kiểm identity. Trên SYN-TONE, kiểm mức giảm đơn điệu với P08 ở 0/50/100 và báo kết quả từng nhóm.
- Nếu giữ ngưỡng 40 % cho mọi đầu vào thỏa ΔE00 = 7, cần duyệt thiết kế mới cho trọng số hoặc phạm vi áp dụng. Đo lại ảnh thật và kiểm tác động lên vùng bảo vệ trước khi đổi công thức. Vế tăng tối đa +0,5 của preset thuộc T-R03-04.
- Tiếp tục T-R03-05 sau khi duyệt cách diễn giải và phép thử của AC-R03-03.
