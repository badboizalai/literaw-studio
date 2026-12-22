---
id: CHG-0040
title: Ngưỡng ΔE00 của LUT ICC (REQ-P04-13) không đạt với lưới 33³/65³
spec: SPEC-P04
status: Proposed
owner:
---
# CHG-0040 — Độ chính xác LUT ICC 33³/65³ (T-P04-09)

## Vì sao
REQ-P04-13 yêu cầu LUT vs moxcms trực tiếp ΔE00 max ≤ 0.5, mean ≤ 0.1. Đo bằng `crates/literaw-color/tests/icc.rs` (TC-GOLD-COLOR-004): 17³ điểm trong gamut đích (gồm mặt biên), lưới Rec.2020 mã hóa sRGB-TRC, nội suy tetrahedral.

| Đích | 33³ mean / max | 65³ mean / max |
|---|---|---|
| sRGB | **0.122 / 1.07** | 0.059 / **0.52** |
| Display P3 | **0.102 / 1.33** | 0.050 / **0.57** |
| AdobeRGB-compatible | 0.099 / **1.10** | 0.044 / **0.60** |
| Rec.2020 γ2.4 | 0.047 / **2.10** | 0.009 / 0.15 |
| Màn hình mBA tổng hợp | 0.071 / **0.76** | 0.028 / 0.39 |

- Nút lưới bằng đúng transform trực tiếp (test `lattice_nodes_equal_direct_transform`), nên sai số là do nội suy.
- Bỏ các mặt biên: sRGB/P3 33³ đạt (max 0.35/0.30); Rec.2020 (max 1.28), AdobeRGB (0.52), mBA (0.52) vẫn vượt.
- Đổi mã hóa lưới sang γ2.4 hoặc γ563/256 (thử tạm): Rec.2020 đạt (max ≤ 0.08), nhưng sRGB/P3/AdobeRGB gần như không đổi (33³ max 1.04–1.33, 65³ max 0.51–0.63). Nhiều khả năng do điểm gãy khi clip ở biên gamut đích nằm giữa ô lưới.
- Phạm vi kết luận: không đạt với nút lấy mẫu trực tiếp. **Chưa thử:** nút không clip (chỉ profile matrix/TRC), khớp nút bằng bình phương tối thiểu, lưới lớn hơn 65³.

## Ảnh hưởng
REQ-P04-13, AC-P04-06, TC-GOLD-COLOR-004; T-P04-09, T-P04-10.

## Delta yêu cầu (đề xuất, chờ duyệt)
### MODIFIED
- REQ-P04-13: LUT vs moxcms trực tiếp: 65³ (export) mean ≤ 0.1, max ≤ 0.65; 33³ (preview) mean ≤ 0.15, max ≤ 2.5. Đường giải tích cho 4 đích chuẩn không đổi.

## Rủi ro & phương án lui
Preview qua ICC màn hình (33³) có thể lệch tới ~2 ΔE00 ở vài màu sát biên gamut. Phương án khác: dùng 65³ cho cả preview (bake ~5 ms, ngân sách 150 ms; LUT 2.2 MB) và/hoặc đổi mã hóa lưới, vẫn cần nới max.

## Ghi chú đối chiếu lcms2
moxcms vs lcms2 đạt với 4 profile matrix/TRC (max ≤ 0.12) nhưng **không đạt** với profile mBA tổng hợp của test này (mean 0.063, max 1.47; spike T-P04-08 đo max 0.058 trên bộ điểm khác). Chưa xác định nguyên nhân.

## Tasks (liên kết tasks.md)
T-P04-09: chờ CHG này.

## Duyệt
