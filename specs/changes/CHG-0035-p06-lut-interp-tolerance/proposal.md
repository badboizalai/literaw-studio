---
id: CHG-0035
title: Dung sai giữa mẫu của LUT 4096 (AC-P06-06) chỉ áp khi độ cong bị chặn
spec: SPEC-P06
status: Approved
owner: Imaging Lead (duyệt theo ủy quyền chủ dự án, 2026-12-22)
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

## Delta (đã duyệt 2026-12-22)
### MODIFIED
- REQ-P06-07 / AC-P06-06: LUT khớp đánh giá trực tiếp ≤ 1e-5 tại `q_i`; giữa các mẫu ≤ 2e-4 **trên các ô có sup|L''| ≤ 2e4**, đo bằng sai phân bậc hai của đánh giá trực tiếp trong ô (bước h/32). Theo h²/8·sup|L''| ≤ 1,5e-4 nên luôn đạt. Tiêu chí ban đầu (sai phân của chính LUT ≤ 6e-4) bị bỏ khi duyệt: đường cong gãy hoặc đổi độ cong trong lòng ô không lộ ra ở điểm mẫu (phản ví dụ 2,56e-4 và 2,40e-4).
- Bổ sung khi duyệt: đường cong chỉnh ảnh thông thường phải đạt 2e-4 ở mọi ô, không ngoại lệ (`everyday_curves_meet_the_bound_everywhere`).
- Plan §2.7: bỏ câu "khoảng cách tối thiểu 0,01 đủ đạt 2e-4".


## Rủi ro & phương án lui
- Đường cong rất dốc (đoạn ~0,01) có thể lệch tới vài mức 8-bit (p99 bảng trên) so với công thức; zigzag cực đoan lệch lớn hơn nhiều. Preview và export dùng cùng LUT nên vẫn nhất quán.
- Phương án khác: tăng LUT_SIZE. Sai số giảm theo bình phương nhưng ca zigzag cần cỡ 70 lần số mẫu, đổi hợp đồng GPU. Không khuyến nghị.

## Sau khi duyệt
Sửa điều kiện trong `crates/literaw-core/tests/curve_bake.rs` (`bake_matches_direct`), cập nhật spec/plan/verification, đặt T-P06-05 thành Done và mở PR.
