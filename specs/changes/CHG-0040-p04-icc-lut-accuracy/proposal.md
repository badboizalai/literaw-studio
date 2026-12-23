---
id: CHG-0040
title: Ngưỡng ΔE00 của LUT ICC (REQ-P04-13) không đạt với lưới 33³/65³
spec: SPEC-P04
status: Approved
owner: Imaging Lead (duyệt theo ủy quyền chủ dự án, 2026-12-23)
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

## Quyết định (2026-12-23)
Duyệt **bản đã đổi** so với đề xuất: lưới 65³ cho **cả export và preview**; bỏ 33³ khỏi đường ICC (không nới ngưỡng cho preview).

### MODIFIED
- REQ-P04-13 / AC-P04-06: LUT 65³ vs moxcms trực tiếp ΔE00 mean ≤ 0.1, max ≤ 0.65. Đường giải tích cho 4 đích chuẩn không đổi.
- Spec §5, plan §3.8, TC-PERF-COLOR-003: chỉ bake 65³ (≤ 150 ms; 2.2 MB ở RGBA16F).
- Contracts: `get_or_bake(dst_icc)` bỏ tham số `size`; golden-manifest thêm `lut_de00_max = 0.65`.

## Mục mở
moxcms vs lcms2 đạt với 4 profile matrix/TRC (max ≤ 0.12) nhưng **không đạt** với profile mBA tổng hợp của test (mean 0.063, max 1.47; spike T-P04-08 đo max 0.058 trên bộ điểm khác). Chưa xác định nguyên nhân. TC-GOLD-COLOR-004 in số đo này nhưng không chặn; gate lcms2 ≤ 0.5 vẫn áp cho profile matrix/TRC.

## Tasks (liên kết tasks.md)
T-P04-09 (PR #281); T-P04-10 dùng LUT 65³ cho preview.
