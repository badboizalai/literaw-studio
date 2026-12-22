---
id: CHG-0026
title: Nới dung sai round-trip Π gần v_max (giới hạn f32 của q)
spec: SPEC-P06
status: Approved
owner: Imaging Lead (duyệt theo ủy quyền chủ dự án, 2026-12-20)
---
# CHG-0026 — REQ-P06-02 / AC-P06-01 không đạt được với `q` kiểu f32

## Vì sao
`encode` trả `q` kiểu f32 (hợp đồng `curve_types.rs`, plan §2.3). Gần `v_max ≈ 75,32`, `T` bão hoà: một ulp của `q` (≈ 6e-8 ở gần 1) tương ứng ≈ 9e-5 tương đối trong `v`. Tính trung gian bằng f64 không giúp được vì sai số nằm ở bước làm tròn `q`. Với s > 1, kênh lớn nhất luôn rơi đúng vào `v_max`.

Đo trên CPU reference (T-P06-02), sai số = `max_c|x'_c − x_c| / max_c|x_c|`, trên lưới 33³ và ramp xám 2·10⁶ điểm:

| `max_c (M_in·x)_c` ≤ | 8 | 16 | 24 | 32 | 48 | không giới hạn |
|---|---|---|---|---|---|---|
| sai số lớn nhất | 2,4e-6 | 5,7e-6 | 1,4e-5 | 1,5e-5 | 3,8e-5 | 9,7e-5 |

11 731 / 35 937 điểm lưới vượt 1e-5. Ramp xám vượt nặng nhất tại x ≈ 73,7 (4,5e-5).

Kiểm chứng nguyên nhân (2026-12-20, probe tạm, không commit; ramp xám và màu bão hoà, x ∈ [2⁻¹⁶, 2¹⁶]): giữ `q` f64 thì sai số lớn nhất 4,6e-13; chỉ làm tròn `q` về f32 thì 9,66e-5.

## Ảnh hưởng
REQ-P06-02, AC-P06-01, TC-UNIT-CRV-001, T-P06-02. Không đổi API, công thức Π hay golden.

## Delta yêu cầu (đã duyệt 2026-12-20)
### MODIFIED
- REQ-P06-02 và AC-P06-01: sai số tương đối **so với `max_c|x_c|`** ≤ 1e-5 khi `max_c (M_in·x)_c ≤ 16`; ≤ 1e-4 cho phần còn lại của [−2⁻⁴, 2¹⁶]³ (gồm s > 1). Xám 0,4667 ± 1e-4 giữ nguyên.

## Rủi ro & phương án lui
- 1e-4 tương đối ≈ 0,00014 EV ở highlight trên 8,7 EV so với xám; không nhìn thấy được.
- Phương án khác: `q` kiểu f64 trong CPU reference (đổi hợp đồng). Đạt 1e-5 trên CPU nhưng GPU vẫn f32 nên parity không được lợi. Không khuyến nghị.

## Sau khi duyệt
Sửa ngưỡng trong `crates/literaw-color/src/curvespace.rs` (test `round_trip_33_cubed`, `grey_ramp`, `grey_value_and_scale`), cập nhật spec/verification, đặt T-P06-02 thành Done.
