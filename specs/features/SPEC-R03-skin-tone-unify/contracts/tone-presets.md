# Bảng preset tông da & trần — SPEC-R03

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa số của 5 preset `skin_tone`, trần bảo đảm, cách kẹp theo Context Profile, quy trình thay đổi |
| Trạng thái | Draft — mọi số `[ƯỚC LƯỢNG]`, chốt qua BAP rút gọn (spec Q1, Q8) |
| Không gian | Phép biến đổi: Oklab LCh (L, C_ok, h_ok); trần/đo: CIELAB D50 (SPEC-R01 `contracts/skin-common.md` §1) |

## 1. Preset (Amount 100)
| id | Tên vi (đề xuất, Q3) | Gốc | ΔL_p (Oklab×100, tại L = 0,70) | Δh_p (° Oklab) | κ_p (chroma) | highlight_soft | Ý đồ |
|---|---|---|---|---|---|---|---|
| `keep` | Giữ nguyên | — | 0 | 0 | 1,00 | 0 | Mặc định |
| `cool_white` | Da sáng lạnh | 冷白皮 · cool-fair | +4 | −4 (về hồng, bớt vàng) | 0,88 | 0 | Bớt vàng, hơi hồng, sáng nhẹ; không xanh xám |
| `warm_white` | Da sáng ấm | 暖白皮 · warm-fair | +3 | +1 | 0,95 | 0 | Sáng, giữ sắc hồng đào |
| `cream` | Da kem | 奶油肌 · creamy | +2 | +2 | 0,88 | 0,30 | Ấm nhẹ, chroma thấp, highlight mềm |
| `honey` | Da mật ong | 蜜糖肌 · honey-glow | −1 | +3 | 1,08 | 0 | Ấm khỏe, không làm sáng |
- Công thức (REQ-R03-06): `L' = L·(1 + A·w·ΔL_p/70)` (thang ΔL tỉ lệ theo L — cùng mức thay đổi **tương đối** cho mọi tông da); `h' = h + A·w·Δh_p`; `C' = max(C·(1 + A·w·(κ_p − 1)), min(C, 0,030))`.
- Hướng hue: da Oklab h ≈ 50–75°; đỏ/hồng có h nhỏ hơn, vàng có h lớn hơn ⇒ "lạnh" = Δh âm.

## 2. Trần bảo đảm (mọi Amount, REQ-R03-08)
| Đại lượng | Trần | Cách bảo đảm |
|---|---|---|
| \|Δh_ab\| mỗi pixel | ≤ 4° | kẹp Δh_ok sau khi quy đổi kiểm tra trên Lab (lặp 1 lần giảm hệ số nếu vượt) |
| C*ab sau/trước | [0,85; 1,10] | kẹp κ hiệu lực theo pixel |
| C*ab trung bình da sau | ≥ min(trước, 12) | sàn `C_floor` + kiểm sau; vượt → giảm A hiệu lực |
| ΔL* trung bình da mặt | ≤ +6 và ≤ `ctx.max_delta_L` (8 mặc định, 4 doanh nghiệp — `context_profiles.json` `max_delta_L_*`) | A hiệu lực = min(A, A_cap) với A_cap tính từ ΔL* dự kiến (tuyến tính theo A) |
| L tại pixel L ≥ 1,0 | không tăng | nhân trọng số `1 − smoothstep(0,95; 1,0; L)` cho ΔL dương |
- A hiệu lực < A yêu cầu ⇒ `SkinMetrics.tone_amount` báo giá trị hiệu lực, UI hiển thị "đã giới hạn" (R06 giải thích).

## 3. Quy trình thêm/sửa preset
1. Đề xuất bởi Trend Curator kèm nguồn (Concept §4.4) và mô tả hướng biến đổi.
2. Imaging kiểm trần §2 và mục tiêu DEC-037(1) (REQ-R03-10).
3. BAP rút gọn (≥ 10 người xem, ≥ 10 ảnh, nhiều nhóm Monk) — REQ-R03-17; báo cáo vào `verification.md`.
4. Đổi số ⇒ tăng `impl_version` lớp `skin_tone`; sidecar lưu id preset nên ảnh cũ render theo bảng mới, có ghi chú phát hành (Q8).
