# Mô hình slider liquify & số đo bộ phận — SPEC-R05

| Mục | Nội dung |
|---|---|
| Mục đích | Tập landmark điều khiển, mô hình dịch `d_i(t)` cho 9 slider, định nghĩa % đổi bộ phận, `disp_max_pct`, `LiquifyMetrics`, trần tuyệt đối |
| Chủ sở hữu | SPEC-R05; R06 dùng định nghĩa số đo §4 |
| Trạng thái | Draft — hệ số `[ƯỚC LƯỢNG]`; trần tuyệt đối chỉ đổi qua CHG |

## 1. Quy ước
- t = giá trị slider / 100 ∈ [−1, 1] (`smile` ∈ [0, 1]); mọi d tuyến tính theo t. Ký hiệu hệ mặt (ξ, η), x̂, ŷ, W, H, I như `warp-math.md` §1.
- `τ(p)` = vị trí dọc chuẩn hóa trên viền mặt: `τ = clamp((η(p) − η_eye)/(η_chin − η_eye), 0, 1)` với η_eye = η trung bình hai tâm mống mắt, η_chin = η(chin_tip).
- `sgn(p) = sign(ξ(p))` (bên trái/phải trục giữa).

## 2. Landmark điều khiển (tên vùng `SPEC-M03/contracts/landmark-regions.md` + phái sinh)
| Tập | Định nghĩa | Ghi chú |
|---|---|---|
| `face_oval` | vòng kín FACEMESH_FACE_OVAL | điểm có τ = 0 (trên tầm mắt) luôn là neo |
| `jaw_contour` (phái sinh) | điểm `face_oval` có τ > 0 | |
| `chin_tip` (phái sinh) | điểm `face_oval` có η lớn nhất | |
| `eye_l`, `eye_r`, `iris_l`, `iris_r` | vùng M03 | tâm mắt c_e = tâm mống mắt; `e_w` = khoảng cách hai khóe |
| `brow_l`, `brow_r` | vùng M03 | luôn là neo (mắt to không kéo mày) |
| `nose` | polygon M03 | trục mũi ξ_n = ξ trung bình các điểm nose |
| `nose_tip` (phái sinh) | điểm `nose` có z nhỏ nhất (gần camera) | |
| `subnasale` (phái sinh) | điểm `nose` có η lớn nhất gần trục (abs(ξ − ξ_n) < 0,05) | |
| `nose_alar_l/r` (phái sinh) | điểm `nose` có abs(ξ − ξ_n) lớn nhất trong dải η ∈ [η_tip − 0,02; η_sub + 0,01] | `n_w` = khoảng cách hai cánh |
| `lips_outer`, `lips_inner` | vùng M03 | `m_w` = khoảng cách hai khóe |
| `mouth_corner_l/r` (phái sinh) | điểm `lips_outer` có ξ cực tiểu/cực đại | |
| neo elip | 24 điểm đều trên r = 0,95 | d = 0 luôn |
- Quy tắc phái sinh chạy mỗi mặt trên landmark hiện có (không hardcode chỉ số) — Q10 spec đề xuất M03 xuất bản chính thức.

## 3. Mô hình dịch (t ∈ [−1, 1])
| Slider | Điểm bị dịch | `d_i(t)` | Trần tuyệt đối (t = ±1) — đại lượng đo |
|---|---|---|---|
| `eye_size` | `eye_*`, `iris_*` mỗi mắt | `q = c_e + (1 + 0,15·t)·(p − c_e)` ⇒ `d = 0,15·t·(p − c_e)` | 15 % — `eye_pct` = đổi `e_w` trung bình hai mắt |
| `eye_distance` | `eye_*`, `iris_*` | `d = 0,03·t·I·(±x̂)` (mỗi mắt ra xa trục giữa khi t > 0) | 6 % — đổi IOD |
| `face_width` | `jaw_contour` | `d = 0,05·t·W·sin(π·τ)·sgn·x̂` | 10 % — đổi độ rộng viền mặt tại τ = 0,5 |
| `jaw_vline` | `jaw_contour` | `w = smoothstep(0,4; 0,75; τ)·(1 − smoothstep(0,92; 1,0; τ))`; `d = −0,05·t·W·w·sgn·x̂ − 0,01·t·H·w·ŷ` | 10 % — đổi độ rộng hàm tại τ = 0,8 |
| `chin` | `jaw_contour` có τ ≥ 0,85, `chin_tip` | `d = 0,03·t·H·smoothstep(0,85; 1,0; τ)·ŷ` (t > 0 dài ra) | 9 % — đổi khoảng `subnasale`→`chin_tip` |
| `nose_width` | `nose` | `d = 0,12·t·(ξ(p) − ξ_n)·W·x̂·w_v`, `w_v` = 1 ở dải cánh mũi, giảm tuyến tính tới 0,3 ở đỉnh sống mũi | 12 % — đổi `n_w` |
| `nose_length` | `nose_tip`, `subnasale`, `nose_alar_*` và điểm `nose` thấp hơn η_tip − 0,02 | `d = 0,06·t·L_n·ŷ`, `L_n` = khoảng (trung điểm hai mày → `nose_tip`) | 6 % — đổi L_n |
| `mouth_size` | `lips_outer`, `lips_inner` | `d = 0,10·t·(ξ(p) − ξ_m)·W·x̂`, ξ_m = tâm miệng | 10 % — đổi `m_w` |
| `smile` (t ∈ [0,1]) | điểm `lips_outer`/`lips_inner` trong bán kính 0,25·m_w quanh mỗi khóe | `w = 1 − smoothstep(0; 0,25·m_w; ‖p − corner‖)`; `d = −0,04·t·m_w·w·ŷ + 0,01·t·m_w·w·(±x̂ ra ngoài)` | 4 % — nâng khóe / m_w |

## 4. Số đo (`LiquifyMetrics`, mỗi mặt) — REQ-R05-09
Đo trên `Q = f(P)` (landmark sau toàn bộ warp, gồm liquify tay và λ hiệu lực).
| Trường | Định nghĩa | Dùng bởi R06 |
|---|---|---|
| `eye_pct` [trái, phải, max abs] | 100·(e_w' / e_w − 1) | G-03 |
| `eye_distance_pct` | 100·(I'/I − 1) | G-04 (bộ phận) |
| `face_width_pct`, `jaw_pct` | 100·(độ rộng'/độ rộng − 1) tại τ = 0,5 / 0,8 | G-04 |
| `chin_pct`, `nose_width_pct`, `nose_length_pct`, `mouth_pct`, `smile_pct` | như bảng §3 | G-04 |
| `disp_max_pct` | 100·max ‖q_i − p_i‖/W trên `jaw_contour` ∪ `nose` ∪ `lips_outer` (không gồm mắt) | G-04, G-07, G-09, trần level `face`, BR-012 |
| `id_drift` | `warp-math.md` §5 | G-13 (đề xuất) |
| `asym_pct` | `warp-math.md` §5 | G-13 (đề xuất) |
| `embed_sim` | cosine (REQ-R05-23) hoặc None | G-13 (đề xuất) |
| `line_bend_max_px`, `line_bend_count` | `warp-math.md` §7 (đoạn trong elip của mặt) | G-08 |
| `lambda_eff` | min(1, λ_fold, λ_id) | UI "đã giới hạn" |
| `limited` | tập ⊆ {`fold`, `identity`} | UI, R06 |
| `active` | có slider ≠ 0 hoặc liquify tay trong elip | G-07 |
- Số đo toàn ảnh (cho liquify tay ngoài mặt): `image_line_bend_max_px`, `image_line_bend_count`.
- Tính ≤ 1 ms/mặt; cập nhật cùng lúc với trường (không debounce khi kéo — R06 tự debounce).

## 5. `scale_to_caps` — REQ-R05-10
- Đầu vào: trần `{disp_max_pct, eye_pct, part_pct: map, id_drift}` (giá trị None = bỏ qua).
- Vì `d(λ·t) = λ·d(t)` và số đo bộ phận/`disp_max_pct` tuyến tính theo λ khi bỏ qua λ_fold: `λ = min(1, min_k cap_k / metric_k(λ=1))`; sau đó kiểm `id_drift` và Jacobian, nếu vi phạm giảm tiếp bằng nhị phân 10 bước.
- Áp: `t_k' = trunc_toward_zero(λ·t_k·100)/100`; trả `{λ, before, after}` cho thông báo R06.
