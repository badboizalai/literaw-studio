---
id: CHG-0035
title: Dung sai giữa mẫu của LUT 4096 (AC-P06-06) chỉ áp khi độ cong bị chặn
spec: SPEC-P06
status: Draft
owner: Imaging Lead (chờ duyệt)
---
# CHG-0035 — REQ-P06-07 / AC-P06-06: ≤ 2e-4 giữa các điểm mẫu không đạt được với LUT 4096

## Vì sao
Tra tuyến tính có sai số ≤ h²/8·sup|L''| với h = 1/4095. PCHIP với x cách nhau 0,01 (như editor) có |L''| cỡ 6·Δy/0,01² = 6e4 trên một kênh, và lớn hơn nhiều khi hợp thành `C_c ∘ F ∘ C_rgb ∘ P` (đạo hàm kênh trong nhân bình phương). Plan §2.7 giả định khoảng cách 0,01 đủ để |L''| ≤ 2,6e4; giả định này sai.

Phản ví dụ nhỏ nhất: chỉ `g = [(0,65; 0), (0,66; 0,896), (0,70; 0)]` + parametric (75, −62, 41, 0; splits 0,05/0,35/0,71) + `lift_blacks = 23` ⇒ sai số 2,22e-4 tại q = 0,65779.

Đo trên CPU reference (T-P06-05, 1000 đường cong mỗi dòng, quét 8 điểm con mỗi ô LUT; probe tạm, không commit):

| Lớp đường cong | số vượt 2e-4 | p50 | p99 | max |
|---|---|---|---|---|
| chỉ RGB, gap 0,01, y bất kỳ | 509 | 2,1e-4 | 4,4e-3 | 6,3e-3 |
| hợp thành, gap 0,01, y bất kỳ | 905 | 7,4e-3 | 3,6e-1 | 5,5e-1 |
| chỉ RGB, gap 0,01, không giảm | 160 | 4,1e-5 | 1,1e-3 | 3,7e-3 |
| hợp thành, gap 0,01, không giảm | 566 | 2,6e-4 | 2,1e-2 | 8,2e-2 |
| chỉ RGB, gap 0,05, y bất kỳ | 337 | 2,2e-5 | 1,4e-3 | 1,9e-3 |
| hợp thành, gap 0,05, không giảm | 251 | 8,1e-5 | 1,8e-3 | 8,2e-3 |

Zigzag 16 điểm (gap 0,01) ở RGB và R cùng lúc: sai số 0,99.

Sai số tại điểm mẫu `q_i` (≤ 1e-5) và ngoại suy ngoài [0, 1] đạt.

## Ảnh hưởng
REQ-P06-07, AC-P06-06, plan §2.7, TC-UNIT-CURVE-006, T-P06-05 (và các task phụ thuộc nó). Không đổi API, kích thước LUT, layout GPU.

## Delta đề xuất
### MODIFIED
- REQ-P06-07 / AC-P06-06: LUT khớp đánh giá trực tiếp ≤ 1e-5 tại `q_i`; giữa các mẫu ≤ 2e-4 **trên các ô có sup|L''| ≤ 1e4**. Test ước lượng bằng sai phân bậc hai của LUT quanh ô: chỉ đòi 2e-4 khi `max |L[k−1] − 2L[k] + L[k+1]| ≤ 6e-4` (k = i, i+1).
- Plan §2.7: bỏ câu "khoảng cách tối thiểu 0,01 đủ đạt 2e-4".

Đã chạy thử tiêu chí này (tạm, không commit): 1000 đường cong × 100 điểm × 3 kênh đạt. Ngưỡng 1,55e-3 (|L''| ≤ 2,6e4) không đạt (2,09e-4) vì sai phân bậc hai ước lượng thấp |L''|.

## Rủi ro & phương án lui
- Đường cong rất dốc (đoạn ~0,01) có thể lệch tới vài mức 8-bit (p99 bảng trên) so với công thức; zigzag cực đoan lệch lớn hơn nhiều. Preview và export dùng cùng LUT nên vẫn nhất quán.
- Phương án khác: tăng LUT_SIZE. Sai số giảm theo bình phương nhưng ca zigzag cần cỡ 70 lần số mẫu, đổi hợp đồng GPU. Không khuyến nghị.

## Sau khi duyệt
Sửa điều kiện trong `crates/literaw-core/tests/curve_bake.rs` (`bake_matches_direct`), cập nhật spec/plan/verification, đặt T-P06-05 thành Done và mở PR.
