---
id: CHG-0084
title: Điều kiện đo ngưỡng khớp màu mặt và cổ
spec: SPEC-R03
status: Approved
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

## Quyết định (duyệt 2026-12-30)

- Giữ nguyên REQ-R03-01/04, công thức P08, giới hạn `|ΔL| ≤ 0,04` và ngưỡng giảm 40 % của AC-R03-03. Không nới tiêu chí.
- T-R03-05 được hoàn thành với phần CPU. Trên SYN-TONE, test chạy trong CI kiểm: ΔE00 giảm đơn điệu ở 0/50/100 với P08; alpha đối chứng giảm ≥ 40 % ở cả bốn nhóm; mức giảm với P08 không thấp hơn số đo ở bảng trên quá 2 điểm phần trăm (mốc chống hồi quy, không phải ngưỡng đạt).
- AC-R03-03 vẫn ghi **chưa đạt**. Giữ phép thử 40 % với P08 ở dạng `ignore` có lý do trỏ tới CHG này. Bỏ `ignore` sau hiệu chỉnh da `IMP-COL-008`, rồi đo trên G3 có quyền sử dụng.
- Chênh 20,7 điểm phần trăm giữa các nhóm L*, trong đó nhóm L* 32 giảm ít nhất, là rủi ro công bằng còn mở. Hiệu chỉnh `IMP-COL-008` phải đo lại chênh lệch này; chưa đo thì chưa được kết luận đạt.
