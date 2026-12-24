---
id: CHG-0048
title: Nâng τ_min của mặt nạ grading từ 0,1 lên 0,22 để lum grading đơn điệu (REQ-P07-12, REQ-P07-14)
spec: SPEC-P07
status: Approved
owner: Imaging Lead
---
# CHG-0048 — λ_L = 0,5 với τ_min = 0,1 làm ramp xám đảo chiều

> **Duyệt 2026-12-24:** phiên chính duyệt theo ủy quyền của chủ dự án. Số đo trên ramp tổng hợp; look của preset chưa được đánh giá bằng mắt.

## Vì sao
REQ-P07-14 / AC-P07-10 yêu cầu ramp xám qua N12 có độ dốc log-log ≥ 0,25 với mọi tổ hợp tham số. Với hằng hiện tại độ dốc xuống **−0,356** (ramp đảo chiều). Plan §2.9 đã dự báo cận này chưa chứng minh được.

Đo trên CPU (TC-UNIT-CG-002, T-P07-07), ramp 2⁻¹²…2⁸, bước 1/32 EV:

- **Lum:** l_s/l_m/l_h ∈ {−100, 0, 100}, l_G = 0, blending 0, balance −100…100. Tệ nhất: l = (−100, 100, −100), balance 79–83.
- **Lum + tint:** l = (−100, 100, −100), s = 100 cho S/M/H, hue 12 bước mỗi bánh xe, blending 0, balance bước 10 (+79, +83). Đây là lấy mẫu, không phải tìm cạn.

| λ_L | τ_min | Lum | Lum + tint | Đạt cả hai |
|---|---|---|---|---|
| 0,5 | 0,1 (hiện tại) | −0,356 | −0,571 | Không |
| 0,27 | 0,1 | 0,268 | 0,052 | Không |
| 0,25 | 0,1 | 0,322 | 0,106 | Không |
| 0,2 | 0,1 | chưa đo | 0,242 | Không |
| 0,27 | 0,15 | chưa đo | 0,368 | Lum chưa đo |
| 0,5 | 0,2 | 0,322 | 0,214 | Không |
| **0,5** | **0,22** | **0,384** | **0,286** | **Có** |
| 0,5 | 0,24 | 0,435 | 0,345 | Có |

Phản ví dụ proptest: l = (0, 68, −63, 0), blending 0, balance 0 → 0,170. Với hằng hiện tại, blending 50 (mặc định) cho lum 0,322 (đạt).

## Đề xuất
### MODIFIED
- REQ-P07-12, plan §2.7: `τ = 0,1 + 0,2·B` → `τ = 0,22 + 0,2·B`. `GradingConsts.tau_min = 0,22`; λ_L giữ 0,5.
- AC-P07-08, REQ-P07-14: cận đạo hàm mặt nạ `1,5/(2τ)` dùng τ mới.

### Phương án khác
- λ_L = 0,27, τ_min = 0,15: mặt nạ đổi ít hơn, nhưng lực kéo lum giảm gần một nửa (±0,5 → ±0,27 EV); cần đo thêm trường hợp chỉ lum.
- Giới hạn REQ-P07-14 cho riêng lum (không tint) và chỉ đổi λ_L = 0,27: một hằng, mặt nạ giữ nguyên; tint mạnh kèm lum vẫn gần phẳng (0,052).

## Rủi ro
- τ mặc định tăng 0,2 → 0,32: ba vùng chồng lấn nhiều hơn, shadows/highlights ở L_p 0,1/0,9 không còn đúng 1. Plan §2.7 và giá trị mong đợi trong `balance_moves_zone_borders` (TC-UNIT-CURVE-013) phải cập nhật.
- Chỉ đo trên ramp tổng hợp; **chưa đánh giá** look của preset (spike S-P07-1).

## Sau khi duyệt
Đổi `tau_min` (`nodes/grading/masks.rs`, ngoài `Files:` của T-P07-07), cập nhật test TC-UNIT-CURVE-013, chạy lại TC-UNIT-CG-002, hoàn tất T-P07-07 và mở PR.
