---
id: CHG-011
title: Điều kiện luminance ± 1% của gamut compression không đạt được với đường cong plan §3.4
spec: SPEC-P04
status: Merged
owner: Imaging Lead
---
# CHG-011 — Luminance trong gamut compression N06

## Vì sao
REQ-P04-08 / AC-P04-04 đòi giữ luminance ± 1%, nhưng đường cong ở plan §3.4 (t = 0.8, L = 1.2, p = 1.2) chỉ **nâng** các kênh có d > t, không bù luminance. Kể cả màu nằm trong Rec.2020 (d ≤ 1) cũng lệch quá 1%.

| Vào (Rec.2020 linear) | Ra | ΔY |
|---|---|---|
| (1, 0, 0) | (1, 0.062, 0.062) | +17.5% |
| (0, 1, 0) | (0.062, 1, 0.062) | +3.0% |
| (0, 0, 1) | (0.062, 0.062, 1) | +98.8% |

Trên 10⁵ màu ngẫu nhiên đều trong [0, 1]³: 14.7% lệch quá 1%. Trong [−0.2, 1]³: 42.5% lệch quá 1%, thêm 5.3% có Y ≤ 0 (không định nghĩa được sai số tương đối).

## Ảnh hưởng (FR/NFR/US/TC/contracts/code bị tác động)
REQ-P04-08, AC-P04-04, TC-UNIT-COLOR-018, plan §3.4; T-P04-04 (`crates/literaw-color/src/gamut.rs`, chưa viết), T-P04-07 (WGSL phải cùng công thức). Contract `gamut_compress` không đổi.

## Delta yêu cầu
Đề xuất **phương án A**: giữ đường cong, thay điều kiện luminance.

### ADDED
- (không)

### MODIFIED
- REQ-P04-08: "… nén về kênh ≥ 0, đơn điệu, giữ luminance ± 1%" → "… nén về kênh ≥ 0, đơn điệu, **không làm giảm kênh nào** (do đó không giảm luminance)".
- AC-P04-04: "luminance lệch ≤ 1%" → "không kênh nào giảm".
- TC-UNIT-COLOR-018 và plan §3.4: đổi theo.

### REMOVED
- Ngưỡng luminance ± 1% của REQ-P04-08: không tương thích với đường cong đã đặc tả.

### Phương án khác
- **B — giữ ± 1%, nhân lại c' với Y/Y':** giữ được tỉ lệ kênh, nhưng blue bão hòa (0, 0, 1) tối còn khoảng một nửa, và màu có Y ≤ 0 (ví dụ (−0.15, −0.1, 1), đèn LED xanh) thành đen hoặc phải thêm nhánh riêng gây gián đoạn. Plan §3.4 và WGSL phải đổi.
- **C — giữ ± 1% trên một tập màu giới hạn:** cần Imaging định nghĩa tập đó (ví dụ màu camera thực); spec hiện không định nghĩa.

## Rủi ro & phương án lui
A: màu rất bão hòa (nhất là blue) sáng hơn sau N06; cần Imaging xem trên ảnh thật. Nếu không chấp nhận được, chuyển sang đường cong bảo toàn luminance bằng CHG mới (đổi `impl_version`).

## Tasks (liên kết tasks.md)
T-P04-04 viết `gamut.rs` và test theo phương án A.

## Duyệt
PO đã ủy quyền duyệt CHG-011 cho phiên điều phối — **Approved & Merged**, chọn phương án A (2026-12-18, DEC-164).
PM: ủy quyền (2026-12-18)  Tech Lead: Approved (2026-12-18)
