# Bảng preset tông da & trần — SPEC-R03

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa số của 5 preset `skin_tone`, trần bảo đảm, cách kẹp theo Context Profile, quy trình thay đổi |
| Trạng thái | Tham chiếu v1 theo CHG-0078; phát hành từng tông khi đạt Monk và BAP |
| Không gian | Phép biến đổi: Oklab LCh (L, C_ok, h_ok); trần/đo: CIELAB D50 (SPEC-R01 `contracts/skin-common.md` §1) |

## 1. Preset (Amount 100)
| id | Tên vi | Gốc | ΔL_p (Oklab×100, tại L = 0,70) | Δh_p (° Oklab) | κ_p (chroma) | highlight_soft | Ý đồ |
|---|---|---|---|---|---|---|---|
| `keep` | Giữ nguyên | — | 0 | 0 | 1,00 | 0 | Mặc định |
| `cool_white` | Da sáng lạnh | 冷白皮 · cool-fair | +4 | −4 (về hồng, bớt vàng) | 0,88 | 0 | Bớt vàng, hơi hồng, sáng nhẹ; không xanh xám |
| `warm_white` | Da sáng ấm | 暖白皮 · warm-fair | +3 | +1 | 0,95 | 0 | Sáng, giữ sắc hồng đào |
| `cream` | Da kem | 奶油肌 · creamy | +2 | +2 | 0,88 | 0,30 | Ấm nhẹ, chroma thấp, highlight mềm |
| `honey` | Da mật ong | 蜜糖肌 · honey-glow | −1 | +3 | 1,08 | 0 | Ấm khỏe, không làm sáng |
- Công thức (REQ-R03-06): `L' = L·(1 + A·w·ΔL_p/70)` (thang ΔL tỉ lệ theo L — cùng mức thay đổi **tương đối** cho mọi tông da); `h' = h + A·w·Δh_p`; `C' = max(C·(1 + A·w·(κ_p − 1)), min(C, 0,030))`.
- Amount 0, opacity 0 và `keep` là identity. Với preset còn lại, tính ứng viên bằng công thức rồi áp trần §2.
- Hướng hue: da Oklab h ≈ 50–75°; đỏ/hồng có h nhỏ hơn, vàng có h lớn hơn ⇒ "lạnh" = Δh âm.

## 2. Trần bảo đảm (mọi Amount, REQ-R03-08/09)
| Đại lượng | Trần | Cách bảo đảm |
|---|---|---|
| \|Δh_ab\| mỗi pixel | ≤ 4° | Đo khoảng cách góc ngắn nhất trong Lab D50, giảm hiệu chỉnh pixel và kiểm lại |
| C*ab sau/trước | [0,85; 1,10] | Giảm hiệu chỉnh pixel và kiểm lại; chroma trước bằng 0 thì giữ 0 |
| C*ab trung bình da sau | ≥ min(trước, 12) | Kiểm sau bước sàn Oklab, giảm Amount hiệu lực nếu vượt trần |
| ΔL* trung bình da mặt | ≤ min(+6, `ResolvedContext.max_delta_l`) (8 mặc định, 4 doanh nghiệp) | Ước lượng Amount ban đầu từ ROI và đo lại trong Lab D50 |
| L tại pixel L ≥ 1,0 | không tăng | Nhân phần tăng L với `1 − smoothstep(0,95; 1,0; L)` trước khi làm dịu highlight |
| Tăng ΔE00 mặt–cổ tại lớp preset | ≤ +0,5 khi `all_skin` có đủ số đo | Dùng plane cổ của M04 và kiểm trên ROI đã chuẩn hóa; giảm Amount hiệu lực toàn mặt/thân cùng hệ số |

- Áp cùng Amount hiệu lực cho mặt/thân trước khi cân các trần pixel. Ước lượng tuyến tính chỉ là ứng viên. Khi vi phạm, giảm hiệu chỉnh về pixel đầu vào và kiểm lại trong Lab D50; nếu chưa có ứng viên đạt thì dùng identity. Dùng chung quyết định Amount trên preview/export. Sau kẹp, vẫn đo các tiêu chí chất lượng ở AC-R03-06/07/10.
- `SkinMetrics.tone_amount` báo Amount hiệu lực bằng phần trăm nguyên (làm tròn xuống, tính cả opacity), không ghi đè Amount yêu cầu trên sidecar. R06 dùng số đo để giải thích cảnh báo.

## 3. Quy trình thay đổi và phát hành
1. Bảng v1 có nguồn nội bộ và hướng biến đổi tham chiếu ở spec §1; không bật tông theo ngữ cảnh.
2. Imaging đo trên G3 và SYN-TONE, kiểm trần §2, mục tiêu DEC-037 và gate Monk. Giữ hệ số `skin_even` 0,8/0,5 và `skin_redness` 0,85; số liệu và BAP ghi trong verification.
3. BAP rút gọn (≥ 10 người xem, ≥ 10 ảnh trải nhiều nhóm Monk, gốc/40/100) theo REQ-R03-17. Cho chọn mỗi preset khác `keep` khi đủ bằng chứng đạt; preset chưa đạt bị ẩn. `keep` luôn khả dụng.
4. Thay số sau duyệt cần CHG, review golden, tăng `impl_version` để vô hiệu cache và quyết định tương thích sidecar trước khi phát hành. Bảng v1 cố định theo id.
