---
id: CHG-0075
title: Tiêu chí khôi phục của dehaze CPU (T-P05-17) không đạt được với ω = 0,95
spec: SPEC-P05
status: Approved
date: 2026-12-26
owner: Imaging Lead
---

## Vấn đề
`tasks.md` T-P05-17 yêu cầu: cảnh tổng hợp J·t + A(1−t) ⇒ dehaze +100 khôi phục J với ΔE00 mean ≤ 3 trong vùng t ≥ 0,3.
`plan.md` §5.1 cố định ω = 0,95: `t = 1 − 0,95·t̂`. Với dark channel ≈ 0, `t = 0,05 + 0,95·t_thật` luôn lớn hơn t thật,
nên còn sương; ở t = 0,3 kênh J = 0 trở lại khoảng 0,09 (tuyến tính).

## Số đo
Cảnh: 256×192, A = 0,8435, 6 màu sáng có một kênh 0,005, dải trên t = 0,01 để ước lượng A; mỗi cảnh một t cố định.
"Lý tưởng" = đúng A, dark channel từng pixel, không min filter, không guided filter (chỉ còn công thức).

| t | 0,3 | 0,4 | 0,5 | 0,6 | 0,7 | 0,8 | 0,9 | trung bình |
|---|---|---|---|---|---|---|---|---|
| lý tưởng, ω = 0,95 | 8,32 | 5,75 | 3,97 | 2,67 | 1,63 | 0,78 | 0,08 | **3,32** |
| lý tưởng, ω = 1,0 | 3,88 | 3,32 | 2,74 | 2,15 | 1,53 | 0,88 | 0,22 | **2,10** |
| bản cài đặt, ω = 0,95 | 8,47 | 5,84 | 4,03 | 2,70 | 1,66 | 0,79 | 0,09 | **3,37** |

Số liệu phụ thuộc cảnh. Bảng màu bão hoà tối hơn (kênh nhỏ nhất 0,01–0,04) với t dốc theo chiều dọc: lý tưởng 3,33, cài đặt 4,53.
Bảng màu sáng với t dốc (trung bình ≈ 0,62): lý tưởng 2,78, cài đặt 3,70 (min filter làm lệch t̂ khoảng −0,004).
Vì vậy tiêu chí hiện tại không xác định được nếu không cố định cảnh, và với ngưỡng t = 0,3 thì từng cảnh không thể ≤ 3.

## Quyết định (Tech Lead duyệt 2026-12-26: phương án A)
**A (khuyến nghị):** giữ ω = 0,95 (cố ý để lại chút sương cho tự nhiên), viết lại tiêu chí trong `tasks.md`:
trung bình các cảnh t cố định 0,3…0,9 (cảnh như trên) **ΔE00 mean ≤ 3,5**, và ở mỗi t giảm ≥ 70% so với ảnh sương
(đo được: 74% ở t = 0,3).
**B:** giữ ngưỡng ≤ 3, đánh giá trên t ∈ [0,5; 0,9] (đo được 1,85). Bỏ vùng khó nhất.
**C:** đổi ω = 1,0 trong `plan.md` §5.1. Đạt ngưỡng nhưng đổi hình ảnh đầu ra (bỏ hết sương).

## Ghi chú pháp lý (không thuộc CHG này, cần main session quyết)
Q-P05-06 (chốt 2026-12-17): mặc định ship phương án không dính bằng sáng chế; guided/DCP sau cờ cho tới khi Legal xác nhận.
T-P05-17 yêu cầu đúng DCP + guided và chưa có cờ. N10 CPU chưa được xác minh là đã nối vào app.
