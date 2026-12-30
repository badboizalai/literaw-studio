# Texture light leak thủ tục (built-in) — SPEC-L03

**Hoãn sau v1 (CHG-0092, REQ-L03-16 / FR-115).** Bảng dưới là thiết kế lưu cho đợt duyệt hậu v1. V1 không sinh texture hay đăng ký key tên texture. Không dùng ảnh/scan bên thứ ba (Hiến chương 8). Mỗi texture sinh tất định từ hàm thuần (seed cố định theo id), ở 1024 px cạnh dài tỉ lệ 3:2, linear Rec.2020, giá trị ∈ [0, 1,5]. Hàm cơ sở: `blob(c, r, col)` = Gaussian 2D mềm tâm c bán kính r nhân màu col; `band(θ, w, col)` = dải chéo góc θ rộng w; `fbm(seed, oct)` = noise đa octave (pcg3d như grain) để làm méo biên; màu cho trong sRGB-display rồi chuyển linear Rec.2020 lúc sinh. Thông số dưới đây là **[ƯỚC LƯỢNG] thẩm mỹ** — Trend Curator duyệt bằng mắt (TC-GOLD-FX-006).

| # | id | key i18n dự kiến (vi gợi ý) | Mô tả sinh | Màu chủ đạo (sRGB) |
|---|---|---|---|---|
| 1 | `builtin:warm_edge` | `effects.leak.texture.warm_edge` (Cam mép phải) | blob lớn ở mép phải x = 1,05, r = 0,45, méo fbm 0,15 | #FF7A2E → #FFC15A |
| 2 | `builtin:red_corner` | `…red_corner` (Đỏ góc trên) | blob góc trên-trái r = 0,35 + vệt mờ ngang | #E8322A |
| 3 | `builtin:golden_band` | `…golden_band` (Dải vàng chéo) | band θ = 35°, w = 0,22, biên fbm | #FFB347 |
| 4 | `builtin:pink_haze` | `…pink_haze` (Hồng mờ) | 2 blob rộng r = 0,6 ở hai cạnh trên, độ mạnh thấp | #FF8FB1 |
| 5 | `builtin:sunset_double` | `…sunset_double` (Hoàng hôn đôi) | blob cam phải + blob tím trái, đối xứng lệch | #FF8A3D, #9B5CFF |
| 6 | `builtin:film_burn` | `…film_burn` (Cháy đầu phim) | dải dọc mép trái w = 0,18, lõi gần trắng, viền đỏ-cam, fbm mạnh | #FFF2D6 → #FF5A1F |
| 7 | `builtin:teal_cool` | `…teal_cool` (Xanh mát) | blob góc dưới-phải r = 0,4 | #3FD1C7 |
| 8 | `builtin:prism_streak` | `…prism_streak` (Vệt cầu vồng) | 3 band hẹp song song θ = 70°, lệch màu R/G/B | phổ |
| 9 | `builtin:soft_white` | `…soft_white` (Sáng trắng mềm) | blob trung tâm-trên r = 0,7, cường độ 0,4 | #FFF6E8 |
| 10 | `builtin:amber_drip` | `…amber_drip` (Hổ phách nhỏ giọt) | 5 blob nhỏ dọc mép trên, r 0,05–0,12, fbm | #FFA62B |
| 11 | `builtin:magenta_flare` | `…magenta_flare` (Lóe tím hồng) | blob + band giao nhau góc trên-phải | #FF3FA4 |
| 12 | `builtin:dusk_gradient` | `…dusk_gradient` (Chuyển chiều tà) | gradient dọc từ trên cam → trong suốt ở 60 % chiều cao | #FF9E5E |

Ghi chú:
- Tên hiển thị trung tính, không gắn thương hiệu phim/máy (Hiến chương 9.3).
- Texture sinh lúc dùng lần đầu, cache đĩa `%LOCALAPPDATA%/LiteRAW/cache/fx/` với key `(id, impl_version)`; hash nội dung ghi trong golden manifest để phát hiện thay đổi ngoài ý muốn.
- Tối thiểu 10 (FR-115); 12 đề xuất cho phép bỏ 2 nếu không qua duyệt thẩm mỹ.
