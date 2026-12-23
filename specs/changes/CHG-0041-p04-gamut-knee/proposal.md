---
id: CHG-0041
title: Knee gamut mapping N18 (k = 0.9) mâu thuẫn ngưỡng ΔE00 0.3 của AC-P04-06
spec: SPEC-P04
status: Review
owner:
---
# CHG-0041 — Knee của gamut mapping N18 (T-P04-10)

## Vì sao
REQ-P04-12 cố định knee k = 0.9; AC-P04-06 đòi màu trong gamut đổi ≤ ΔE00 0.3. Với công thức plan §3.8, màu nằm trên biên gamut luôn bị giảm chroma còn `0.9 + 0.1·tanh(1) = 0.976` lần, nên hai yêu cầu không cùng đạt được.

Đo trên lưới 17³ trong gamut đích (4 913 màu, mã hóa sRGB-TRC, gồm mặt biên), ΔE00 MT-0 trước và sau `GamutMap::map`:

| k | sRGB max | Display P3 max | AdobeRGB max | Rec.2020 max | Số màu > 0.3 (sRGB / P3 / Adobe / 2020) |
|---|---|---|---|---|---|
| **0.9 (spec)** | **0.938** | **1.971** | **0.971** | **2.351** | 1501 / 1611 / 1602 / 1696 |
| 0.95 | 0.483 | 1.027 | 0.500 | 1.223 | 272 / 499 / 410 / 559 |
| 0.97 | 0.293 | 0.618 | 0.304 | 0.745 | 0 / 121 / 3 / 213 |
| 0.98 | 0.197 | 0.410 | 0.204 | 0.503 | 0 / 28 / 0 / 59 |
| **0.99** | 0.099 | 0.204 | 0.103 | 0.251 | 0 / 0 / 0 / 0 |

Hệ quả thứ hai: AC-P04-06 cũng đòi đường giải tích khớp đường LUT ICC (mean ≤ 0.1, max ≤ 0.65). Đường ICC chỉ gamut-map vào Rec.2020, phần vượt gamut đích do moxcms kẹp lúc bake. Cùng lưới trong gamut đích:

| k | sRGB mean / max | Display P3 | AdobeRGB | Rec.2020 |
|---|---|---|---|---|
| **0.9 (spec)** | **0.172 / 0.888** | **0.155 / 1.143** | **0.186 / 0.935** | 0.011 / 0.366 |
| 0.99 | 0.056 / 0.506 | 0.050 / 0.577 | 0.042 / 0.589 | 0.012 / 0.165 |

Với màu **ngoài** gamut đích (lưới 17³ Rec.2020, k = 0.9), hai đường khác nhau về bản chất: giảm chroma giữ hue so với kẹp từng kênh. ΔE00 mean 1.9–4.2, max 18.2–21.1 với sRGB/P3/AdobeRGB. Đổi k không sửa được điều này.

Ngoài ra AC-P04-09 (ảnh RGB xuất lại cùng không gian, ΔE00 max ≤ 0.5) nhiều khả năng cũng không đạt với k = 0.9, vì riêng knee đã tới 0.94–2.35. Chưa đo cả chuỗi (N06-RGB chưa có).

## Ảnh hưởng
REQ-P04-12, AC-P04-06 (và AC-P04-09), TC-UNIT-COLOR-020; plan §3.8; `GamutMap::new` (`crates/literaw-color/src/gamut.rs`). Shader không đổi: `knee` nằm trong uniform.

## Delta yêu cầu (đề xuất, chờ duyệt)
### MODIFIED
- REQ-P04-12, plan §3.8: k = **0.99** (thay 0.9). Ngưỡng ΔE00 0.3 giữ nguyên.
- AC-P04-06: so đường giải tích với LUT ICC trên màu **trong gamut đích** (ngưỡng mean ≤ 0.1, max ≤ 0.65 giữ nguyên). Màu ngoài gamut chỉ yêu cầu giữ hue < 1° ở đường giải tích.

## Rủi ro & phương án lui
- k = 0.99 gần như kẹp chroma tại biên: màu ngoài gamut dồn vào 1% chroma cuối, chuyển sắc rất bão hòa có thể bệt hơn k = 0.9. Chưa đánh giá bằng mắt.
- Phương án khác: giữ k = 0.9 và nới ngưỡng knee lên max ≤ 2.4 (mean ≤ 0.25); khi đó ngưỡng giải tích vs ICC và AC-P04-09 cũng phải nới.
- Phương án khác cho màu ngoài gamut: gamut-map vào primaries của ICC đích trước LUT. Chỉ làm được với profile matrix/TRC, không với profile LUT.

## Trạng thái mã khi chờ duyệt
Mã theo đúng spec (k = 0.9). Test `knee_changes_in_gamut_colours_by_at_most_0_3` (TC-UNIT-COLOR-020) để `#[ignore]` kèm mã CHG này; test giải tích vs ICC chỉ xét màu dưới knee. Nếu duyệt k = 0.99: đổi hằng số, bỏ `#[ignore]`, mở test ICC ra toàn lưới trong gamut đích.

## Tasks (liên kết tasks.md)
T-P04-10: chờ CHG này.

## Duyệt
