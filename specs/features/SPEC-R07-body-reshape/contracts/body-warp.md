# SPEC-R07 — Trường warp thân và ghép với R05 (DRAFT)

Lõi toán (MLS similarity ngược, B-spline, Jacobian, Lanczos2, đường thẳng nền) **dùng nguyên** `SPEC-R05/contracts/warp-math.md`; tài liệu này chỉ ghi phần khác.

## 1. Ánh xạ ngược
Cặp điều khiển (q_i = p_i + d_i → p_i), trọng số `w_i = 1/(‖q_i − v‖² + ε)`, ε = (0,002·B)². Giải tại nút lưới 65 (theo `x̂_b`) × 129 (theo `ŷ_b`) phủ hộp ảnh hưởng.

## 2. Hộp ảnh hưởng & falloff
Hộp H (hệ thân): x ∈ [−(max biên) − 0,25, max biên + 0,25], s ∈ [−0,1, 1,1], cắt theo khung ảnh. Falloff theo khoảng cách chuẩn hóa tới biên hộp `r_H` ∈ [0, 1] (1 = trên biên): `φ = 1 − smoothstep(0,8; 1,0; r_H)`; u = 0 ngoài H. Trên cạnh hộp trùng khung ảnh, φ không giảm (neo khung đã giữ u = 0 ở mép).

## 3. Ghép trường (DEC-117 (đề xuất))
Thứ tự tác dụng thuận: slider mặt (R05) → thân (R07) → liquify tay (R05). Ánh xạ ngược tổng cho pixel đích v:
```
v1 = b_manual(v)        // R05 liquify_manual
v2 = b_body(v1)         // R07, tổng các lớp thân (mỗi lớp có falloff riêng; cộng trường)
src = b_faces(v2)       // R05 liquify_face
```
Lấy mẫu ảnh tại `src` một lần (Lanczos2 kẹp / song tuyến khi kéo). Nhiều lớp thân chồng hộp: cộng trường như R05 đa mặt. Landmark mặt (M03) và guides thân đều ở không gian ảnh gốc; vì neo §2.3.3 của `body-models.md` giữ elip mặt chỉ tịnh tiến, `b_faces` không cần biến đổi landmark theo trường thân.

## 4. Jacobian & λ
- det J của ánh xạ tổng ∈ [0,25; 4] tại mọi nút lưới thân; vi phạm → λ_fold (nhị phân 10 bước) chỉ nhân trường thân (REQ-R07-09); nếu vi phạm còn khi λ_fold = 0 (do R05) → thuộc R05.
- `oob`: sau λ_fold, kiểm b(v) cho nút lưới + mẫu biên khung (mỗi 8 px); nếu ra ngoài ảnh > 0,5 px → λ_oob (nhị phân 10 bước). Không inpainting, không kéo giãn biên (BLK-012, DEC-119 (đề xuất)).

## 5. Đường thẳng nền
Như REQ-R05-12..14 với: vùng ảnh hưởng = {‖u_body‖ > 0,25 px} giãn 0,1·B; độ dài đoạn tối thiểu max(0,1·B; 40 px analysis); bán kính bảo vệ 0,04·B. Cache đoạn thẳng dùng chung với R05 (theo ảnh).

## 6. CPU/GPU, tile
- CPU f64 giải lưới; GPU nhận hệ số B-spline đã prefilter (như R05). Parity ≤ 0,02 px.
- Halo tile = ⌈max‖u_tổng‖⌉ + 3 px; trường độc lập độ phân giải ⇒ preview/export dùng chung lưới.
- Tham số thân 0 hoặc không có lớp ⇒ bỏ `b_body` (identity, bit-identical).
