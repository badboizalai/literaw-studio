---
id: CHG-0047
title: Nâng hằng co chroma K_C từ 4 lên 5 (REQ-P09-04, AC-P09-03)
spec: SPEC-P09
status: Approved
owner: Imaging Lead
---
# CHG-0047 — K_C = 4 không đạt giảm 90 % std sắc độ của AC-P09-03

> **Duyệt 2026-12-24:** phiên chính duyệt theo ủy quyền của chủ dự án. Số đo là ảnh tổng hợp; chưa đo trên ảnh G2 thật.

## Vì sao
REQ-P09-05 / AC-P09-03 yêu cầu std C₁, C₂ trên patch phẳng giảm ≥ 90 % (còn ≤ 10 %) ở SYN-NOISE ISO 6400, luma 50, chroma 50. Với `k_C = 4·chroma/100` hiện tại chỉ đạt 88,7 %.

Đo bằng TC-GOLD-DET-001 (T-P09-11, CPU, 1024×512, a = 3e-3, b = 1,6e-5, mô hình nhiễu ước lượng từ ảnh), std còn lại tệ nhất trên 8 patch × 2 kênh:

| K_C tương đương | Cách đo | Std còn lại | Đạt |
|---|---|---|---|
| 4 | chroma 50 | 11,34 % | Không |
| ≈ 5 (5,04) | chroma 63 | 5,91 % | Đạt |

Khớp spike T-P09-12 (`verification.md` §3): base C↓ 87,7 %; k_C = 5 cho C↓ 93,1 %, ΔPSNR +11,67 dB, μΔ 0,42 %.

## Đề xuất
### MODIFIED
- REQ-P09-04: `k_C = 4·chroma/100` → `k_C = 5·chroma/100`.

## Rủi ro
- Texture màu thật bị co mạnh hơn (spike: lá cây G4 ΔPSNR −1,23 dB → −1,67 dB ở ISO 6400).
- Số đo là ảnh tổng hợp; **chưa đo** trên ảnh G2 thật.

## Sau khi duyệt
Đổi `DenoiseConsts::K_C`, tăng `DENOISE_IMPL`, bỏ `#[ignore]` ở `tc_gold_det_001_chroma_std`, tạo lại `testdata/golden/detail/baseline.csv` (đổi có chủ đích) rồi Imaging ký.
