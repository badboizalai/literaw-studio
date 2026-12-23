---
id: CHG-0043
title: So preview với export ở kích thước preview (REQ-P09-06, AC-P09-04)
spec: SPEC-P09
status: Approved
owner: Imaging Lead (duyệt theo ủy quyền chủ dự án, 2026-12-23)
---
# CHG-0043 — SSIM ≥ 0,98 của AC-P09-04 không đạt được khi phóng preview về L0

## Vì sao
AC-P09-04 so preview L1/L2 **phóng về L0** với export L0 trên ảnh ISO cao. Export còn nhiễu và chi tiết ở tần số mà L1/L2 không chứa được, nên có một trần SSIM không phụ thuộc mã N04N/N10D.

**Trần** = SSIM giữa export và chính export đó thu nhỏ (box 2×2) rồi phóng lại. Preview hiện bám trần, lệch ≤ 0,0015 ở mọi dòng dưới đây.

Đo trên CPU reference (T-P09-10; probe tạm, không commit). Ảnh tổng hợp 512×384, cạnh mềm σ ≈ 1 px, nhiễu theo `ISO_AB` của `tools/dev/syn_noise.py`, Ψ = DRT v1 + OETF sRGB, SSIM Gauss 11×11 trên L* (`docs/08-qa/04` §3), phóng song tuyến.
- *Mặc định*: tham số RAW mặc định. *Mạnh*: luma/chroma 60, sharpen 80, radius 1,5, detail 100, mask 40.
- Mỗi ô: L1 / L2. In đậm: dưới 0,98.

| ISO | Tham số | Trần ở L0 | Preview ở L0 (AC hiện tại) | Preview ở kích thước preview (đề xuất) |
|---|---|---|---|---|
| 400 | mặc định | 0,9824 / **0,9784** | 0,9822 / **0,9778** | 0,9998 / 0,9998 |
| 400 | mạnh | 0,9978 / 0,9942 | 0,9979 / 0,9928 | 0,9993 / 0,9994 |
| 1600 | mặc định | **0,9537** / **0,9460** | **0,9534** / **0,9453** | 0,9993 / 0,9997 |
| 1600 | mạnh | 0,9962 / 0,9928 | 0,9966 / 0,9918 | 0,9991 / 0,9996 |
| 3200 | mặc định | **0,8793** / **0,8607** | **0,8789** / **0,8601** | 0,9981 / 0,9994 |
| 3200 | mạnh | 0,9910 / 0,9871 | 0,9916 / 0,9866 | 0,9985 / 0,9995 |
| 6400 | mặc định | **0,7497** / **0,7092** | **0,7497** / **0,7085** | 0,9951 / 0,9987 |
| 6400 | mạnh | **0,9766** / **0,9701** | **0,9770** / **0,9701** | 0,9975 / 0,9989 |
| 12800 | mặc định | **0,5895** / **0,5170** | **0,5910** / **0,5161** | 0,9899 / 0,9973 |
| 12800 | mạnh | **0,9430** / **0,9299** | **0,9432** / **0,9302** | 0,9952 / 0,9973 |

- Phóng bicubic (Catmull-Rom) chỉ nâng trần tối đa 0,024 (ISO 12800 mặc định); không dòng nào ở trên từ dưới 0,98 lên đạt.
- So ở L0 cũng không bắt được lỗi: với cảnh nhiễu vừa (σ² = 1e-3·μ + 1e-4, tham số mạnh), bỏ hẳn quy tắc theo level ở cả hai node vẫn được 0,9842 ở L2, gần bằng mã đúng (0,9848).
- So ở kích thước preview, ISO 6400, mạnh, L2: mã đúng 0,9989; N04N không đổi theo level 0,9959; N10D không đổi theo level 0,9779.

### Vì sao báo cáo trước ghi 0,9456
Test cũ dùng ảnh 128×96 với khối cạnh cứng 1 px, dù chú thích ghi "cạnh mềm", và SSIM cửa sổ 8×8 trên kênh tuyến tính thay cho SSIM của tài liệu QA. Trần của ca đó là 0,9378. Tắt cả nhiễu, N04N và N10D vẫn chỉ được 0,930–0,952 ở L1.

## Ảnh hưởng
REQ-P09-06, AC-P09-04, TC-INT-DET-001, T-P09-10; T-P09-11 phụ thuộc T-P09-10. Không đổi mã sản phẩm, hằng số, API.

## Đề xuất
Giữ ngưỡng 0,98, đổi kích thước so sánh cho khớp REQ-P11-18 ("thu về cùng kích thước, box filter linear").

### MODIFIED
- REQ-P09-06: "ảnh preview (L2, phóng về L0) SHALL SSIM ≥ 0,98 so export L0" → "ảnh preview (L1, L2) SHALL SSIM ≥ 0,98 so export L0 cùng tham số **thu về kích thước preview (box 2×2 tuyến tính)**".
- AC-P09-04: "(phóng cùng kích thước)" → "(export thu về kích thước preview, box 2×2 tuyến tính)".
- TC-INT-DET-001: thêm đối chứng ở L2, mã đúng phải có SSIM cao hơn khi N04N hoặc N10D không đổi theo level. Riêng ngưỡng 0,98 là lỏng: thiếu quy tắc N04N vẫn vượt.

## Phương án khác
- Giữ so ở L0, chỉ áp cho ISO thấp: loại đúng nhóm ảnh mà AC nhắm tới, và vẫn không bắt được lỗi tỉ lệ. Không khuyến nghị.

## Rủi ro
- Người dùng xem preview thu nhỏ sẽ không thấy nhiễu còn lại trong export ở 100 %. AC mới không đo điều này; gợi ý `edit.detail.zoom_hint` (REQ-P09-10) hiện chỉ gắn với làm nét.
- Số đo là ảnh tổng hợp với nhiễu trắng. **Chưa đo** trên 10 ảnh G2 thật (chưa có trong repo); nhiễu sau demosaic có tương quan nên trần thật có thể khác.

## Sau khi duyệt
Sửa REQ-P09-06 và AC-P09-04, xóa test `preview_upscaled_matches_export` (đang `#[ignore]`) trong `crates/literaw-core/tests/detail_preview.rs`, đặt T-P09-10 thành Done.
