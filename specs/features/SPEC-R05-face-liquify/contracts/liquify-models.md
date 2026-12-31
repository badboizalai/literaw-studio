# Mô hình slider liquify & số đo bộ phận — SPEC-R05

| Mục | Nội dung |
|---|---|
| Mục đích | Tập landmark điều khiển, mô hình dịch `d_i(t)` cho 9 slider, định nghĩa % đổi bộ phận, `disp_max_pct` (theo IOD — DEC-080), `LiquifyMetrics`, trần tuyệt đối |
| Chủ sở hữu | SPEC-R05; R06 dùng trực tiếp định nghĩa số đo §4 |
| Trạng thái | Approved (CHG-0089, sửa theo CHG-0093) — hệ số khởi đầu `[ƯỚC LƯỢNG]` kiểm chứng ở T-R05-02/03; trần tuyệt đối chỉ đổi qua CHG |

## 1. Quy ước
- t = giá trị slider / 100 ∈ [−1, 1] (`smile` ∈ [0, 1]); mọi d tuyến tính theo t. Ký hiệu hệ mặt (ξ, η), x̂, ŷ, W, H, I như `warp-math.md` §1.
- `τ(p)` = vị trí dọc chuẩn hóa trên viền mặt: `τ = clamp((η(p) − η_eye)/(η_chin − η_eye), 0, 1)` với η_eye = η trung bình hai tâm mống mắt, η_chin = η(chin_tip).
- `W_τ` = độ rộng vòng `face_oval` theo x̂ tại τ (cạnh vòng cắt cao độ đó); `L_c` = khoảng `subnasale` → `chin_tip`.
- `sgn(p) = sign(ξ(p))` (bên trái/phải trục giữa).

## 2. Landmark điều khiển (tên vùng M03 `crates/literaw-ai/src/face/regions.rs` + phái sinh R05)
| Tập | Định nghĩa | Ghi chú |
|---|---|---|
| `face_oval` | `FACE_OVAL` (vòng kín M03) | điểm có τ = 0 (trên tầm mắt) luôn là neo |
| `jaw_contour` (phái sinh R05) | điểm `face_oval` có τ > 0 | |
| `chin_tip` (phái sinh R05) | điểm `face_oval` có η lớn nhất | đối chiếu `NME34["chin"]` trong test T-R05-03 |
| `eye_left`, `eye_right`, `iris_left`, `iris_right` | `EYE_LEFT/RIGHT`, `IRIS_LEFT/RIGHT_CENTER`, `IRIS_LEFT/RIGHT_RING` (M03) | tâm mắt c_e = tâm mống mắt; `e_w` = khoảng cách hai khóe mắt |
| `brow_left`, `brow_right` | `BROW_LEFT/RIGHT` (M03) | luôn là neo (mắt to không kéo mày) |
| `nose` | `NOSE` (polygon M03) | trục mũi ξ_n = ξ trung bình các điểm `nose` |
| `nose_tip` (phái sinh R05) | điểm trong 478 landmark thuộc hộp mũi có z nhỏ nhất (gần camera) | đối chiếu `NME34["nose_tip"]` trong test T-R05-03 |
| `subnasale` (phái sinh R05) | điểm `nose` có η lớn nhất gần trục (abs(ξ − ξ_n) < 0,05) | đối chiếu `NME34["subnasale"]` trong test T-R05-03 |
| `nose_alar_left/right` (phái sinh R05) | điểm `nose` có abs(ξ − ξ_n) lớn nhất bên trái/phải trong dải η ∈ [η_tip − 0,02; η_sub + 0,01] | `n_w` = khoảng cách hai cánh; đối chiếu `NME34["nose_ala_left/right"]` |
| `lips_outer`, `lips_inner` | `LIPS_OUTER`, `LIPS_INNER` (M03) | `m_w` = khoảng cách hai khóe |
| `mouth_corner_left/right` (phái sinh R05) | điểm `lips_outer` có ξ cực đại/cực tiểu | đối chiếu `NME34["mouth_corner_left/right"]` |
| neo elip | 24 điểm đều trên r = 0,95 | d = 0 luôn |
- Quy tắc phái sinh thuộc R05 (Q10), chạy trên các vùng đã xuất bản của M03 mà không sửa SPEC-M03 đã Approved, và có unit test đối chiếu `NME34` trên `canonical_face_model`.

## 3. Mô hình dịch (t ∈ [−1, 1])
| Slider | Điểm bị dịch | `d_i(t)` | Trần tuyệt đối (t = ±1) — đại lượng đo |
|---|---|---|---|
| `eye_size` | `eye_left/right`, `iris_left/right` mỗi mắt | `q = c_e + (1 + 0,15·t)·(p − c_e)` ⇒ `d = 0,15·t·(p − c_e)` | 15 % — `eye_pct` = đổi `e_w` trung bình hai mắt |
| `eye_distance` | `eye_left/right`, `iris_left/right` | `d = 0,03·t·I·(±x̂)` (mỗi mắt ra xa trục giữa khi t > 0) | 6 % — đổi IOD |
| `face_width` | `jaw_contour` | `d = 0,05·t·W_{0,5}·sin(π·τ)·sgn·x̂` | 10 % — đổi độ rộng viền mặt tại τ = 0,5 |
| `jaw_vline` | `jaw_contour` | `w = smoothstep(0,4; 0,75; τ)·(1 − smoothstep(0,92; 1,0; τ))`; `d = −0,05·t·W_{0,8}·w·sgn·x̂ − 0,01·t·H·w·ŷ` | 10 % — đổi độ rộng hàm tại τ = 0,8 |
| `chin` | `jaw_contour` có τ ≥ 0,85, `chin_tip` | `d = 0,09·t·L_c·smoothstep(0,85; 1,0; τ)·ŷ` (t > 0 dài ra) | 9 % — đổi khoảng `subnasale`→`chin_tip` |
| `nose_width` | `nose` | `d = 0,12·t·(ξ(p) − ξ_n)·W·x̂·w_v`, `w_v` = 1 ở dải cánh mũi, giảm tuyến tính tới 0,3 ở đỉnh sống mũi | 12 % — đổi `n_w` |
| `nose_length` | `nose_tip`, `subnasale`, `nose_alar_left/right` và điểm `nose` thấp hơn η_tip − 0,02 | `d = 0,06·t·L_n·ŷ`, `L_n` = khoảng (trung điểm hai mày → `nose_tip`) | 6 % — đổi L_n |
| `mouth_size` | `lips_outer`, `lips_inner` | `d = 0,10·t·(ξ(p) − ξ_m)·W·x̂`, ξ_m = tâm miệng | 10 % — đổi `m_w` |
| `smile` (t ∈ [0,1]) | điểm `lips_outer`/`lips_inner` trong bán kính 0,25·m_w quanh mỗi khóe | `w = 1 − smoothstep(0; 0,25·m_w; ‖p − corner‖)`; `d = −0,04·t·m_w·w·ŷ + 0,01·t·m_w·w·(±x̂ ra ngoài)` | 4 % — nâng khóe / m_w |

## 4. Số đo (`LiquifyMetrics`, mỗi mặt) — REQ-R05-09
Đo trên `Q = f(P)`, với `f` là nghịch đảo số của trường áp lên ảnh (`warp-math.md` §2), gồm liquify tay, `protect_lines` và λ hiệu lực; số báo ra là thay đổi ảnh thật sự nhận. R06 đọc trực tiếp các trường này, không quy đổi lại mẫu số (`SPEC-R06/contracts/guardrail-rules.md` §1).
| Trường | Định nghĩa | Dùng bởi R06 |
|---|---|---|
| `eye_pct` [trái, phải, max abs] | 100·(e_w' / e_w − 1) | G-03 |
| `eye_distance_pct` | 100·(I'/I − 1) | G-04 (bộ phận) |
| `face_width_pct`, `jaw_pct` | 100·(độ rộng'/độ rộng − 1) tại τ = 0,5 / 0,8 | G-04 |
| `chin_pct`, `nose_width_pct`, `nose_length_pct`, `mouth_pct`, `smile_pct` | như bảng §3 | G-04 |
| `disp_max_pct` | `100·max ‖q_i − p_i‖ / I` (với `I = IOD`, theo DEC-080) trên `jaw_contour ∪ nose ∪ lips_outer` (không gồm mắt) | G-04, G-07, G-09, trần level `face`, BR-012 |
| `id_drift` | `warp-math.md` §5 | G-13 |
| `asym_pct` | `warp-math.md` §5 | G-13 |
| `embed_sim` | `None` ở v1 (Q2, hoãn sau v1) | — |
| `line_bend_max_px`, `line_bend_count` | `warp-math.md` §7 (đoạn trong elip của mặt) | G-08 |
| `lambda_eff` | min(1, λ_fold, λ_id) | UI "đã giới hạn" |
| `limited` | tập ⊆ {`fold`, `identity`} | UI, R06 (G-13) |
| `active` | có slider ≠ 0 hoặc liquify tay trong elip | G-07 |
- Số đo toàn ảnh (`ImageLiquifyMetrics`, cho liquify tay ngoài mặt): `image_line_bend_max_px`, `image_line_bend_count` (R06 `GuardInputs.image_line_bend_count`).
- Tính ≤ 1 ms/mặt; cập nhật cùng lúc với trường (không debounce khi kéo — R06 tự debounce).

## 5. `scale_to_caps` — REQ-R05-10
- Đầu vào: trần `{disp_max_pct, eye_pct, part_pct: map, id_drift}` (giá trị None = bỏ qua). Trần tuyệt đối §3 của cả 9 bộ phận luôn áp thêm, so đúng giá trị trần (không cộng dung sai), vì các slider cộng dồn: `smile` cũng kéo rộng miệng, `face_width` cũng đổi độ rộng hàm, `nose_length` cũng đổi khoảng cằm.
- Ước lượng tuyến tính từ các tỉ số trần/số đo, với cận trên là λ của bộ giữ hình học. Kiểm lại trên các slider đã cắt về 0 bằng TPS thật, gồm mọi trần, `id_drift` và Jacobian. Nếu ước lượng dương đạt, tìm tiếp về phía cận trên. Nếu ước lượng vi phạm, tìm giữa 0 và ước lượng. Mỗi lần tìm dùng nhị phân 10 bước.
- Áp: `t_k' = trunc_toward_zero(λ·t_k·100)/100`; trả `{λ, before, after}` cho thông báo R06.
- Với kéo tay, người gọi (T-R05-08) phải giải trường từ `after` để tổ hợp không vượt trần tuyệt đối; giá trị slider đã lưu giữ nguyên.
