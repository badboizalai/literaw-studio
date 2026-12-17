# Toán warp — SPEC-R05

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa duy nhất cho hệ toạ độ mặt, MLS ngược, lưới & falloff, nội suy, chống gập, giữ nhận diện, đường thẳng nền, liquify tay, resample |
| Chủ sở hữu | SPEC-R05 (R06 chỉ đọc số đo) |
| Trạng thái | Draft — hằng số `[ƯỚC LƯỢNG]` chốt sau spike T-R05-02 và BAP |

## 1. Hệ toạ độ mặt
- Landmark M03 ở analysis space (chuẩn hóa) → pixel N15 mức ℓ: `p = GeomMap⁻¹(p_analysis)·(w_ℓ, h_ℓ)` (SPEC-P10). Mọi phép dưới đây trong pixel N15 mức ℓ; hằng số viết theo `W` = `face_w`, `H` = `face_h`, `I` = `IOD` (đã quy về mức ℓ).
- `c` = trọng tâm `face_oval`; `x̂ = (iris_left − iris_right)/‖·‖` (trái/phải theo chủ thể); `ŷ = rot90(x̂)` đổi dấu sao cho `ŷ·(chin_tip − c) > 0`.
- Toạ độ mặt `(ξ, η) = ((p − c)·x̂ / W, (p − c)·ŷ / H)`. Elip ảnh hưởng: `r(v) = √((ξ/1,1)² + (η/0,9)²)`.
- Lưới: 65×65 nút đều trên hộp `ξ ∈ [−1,1; 1,1]`, `η ∈ [−0,9; 0,9]` (xoay theo x̂) — số nút cố định ⇒ độc lập độ phân giải.

## 2. MLS ngược (Schaefer, McPhail & Warren 2006)
- Cặp điều khiển: nguồn `p_i` (landmark gốc), đích `q_i = p_i + d_i` (`liquify-models.md` §3); neo: landmark điều khiển không bị chọn (d = 0) + 24 điểm đều trên elip r = 0,95 (d = 0).
- Ta cần ánh xạ ngược `b: đích → nguồn` nên giải MLS với vai trò hoán đổi (điều khiển q_i → p_i), tránh phải nghịch đảo số.
- Với điểm đích v: `w_i = 1/(‖q_i − v‖² + ε)`, ε = (0,002·W)².
  - `q* = Σ w_i q_i / Σ w_i`, `p* = Σ w_i p_i / Σ w_i`, `q̂_i = q_i − q*`, `p̂_i = p_i − p*`.
  - Ký hiệu `x⊥ = (−x_y, x_x)`. `A_i = w_i · [q̂_i ; −q̂_i⊥] · [(v − q*) ; −(v − q*)⊥]ᵀ` (ma trận 2×2, hai hàng là vector).
  - **Similarity (mặc định):** `μ_s = Σ w_i ‖q̂_i‖²`; `b(v) = Σ_i p̂_i · A_i / μ_s + p*` (p̂_i là vector hàng).
  - **Rigid (phương án):** `f⃗ = Σ_i p̂_i · A_i`; `b(v) = ‖v − q*‖ · f⃗/‖f⃗‖ + p*` (‖f⃗‖ < 1e-9 ⇒ b(v) = v − q* + p*).
- Trường `u(v) = (b(v) − v)·φ(r(v))`, `φ(r) = 1 − smoothstep(0,75; 1,0; r)`; `u = 0` khi r ≥ 1.
- Tính bằng f64 trên CPU (mỗi nút độc lập ⇒ tất định); kết quả lưu f32.
- **Thuận** (cho số đo và khả nghịch): `f(v)` = MLS với điều khiển p_i → q_i, cùng công thức; chỉ dùng cho landmark (478 điểm) và mẫu đường thẳng.

## 3. Nội suy & lấy mẫu
- Trường pixel = B-spline lập phương đều trên lưới (C², không vọt lố); hệ số B-spline lọc trước (prefilter) để nội suy đúng giá trị nút.
- Lấy mẫu ảnh tại `b(v) = v + u(v)`: export/render dừng = Lanczos2 tách được, kết quả kẹp vào [min, max] của 4 mẫu song tuyến gần nhất (chống ringing quanh mi/tóc); khi kéo = song tuyến. Làm việc trên linear Rec.2020 (N15).
- Pixel có `u = 0` (ngoài mọi elip và không có liquify tay) giữ bit gốc.

## 4. Chống gập (REQ-R05-07)
- Jacobian của b tại nút (sai phân trung tâm trên lưới, quy về pixel): `J = I + ∂u/∂v`; điều kiện `det J ∈ [0,25; 4]` và `J` không đổi dấu.
- Vi phạm ⇒ λ_fold = max λ ∈ [0, 1] (nhị phân 10 bước) sao cho trường từ dịch `λ·d_i` thỏa; áp cho mọi d của mặt (giữ tỉ lệ giữa các slider).
- Với trường tổng nhiều mặt + liquify tay: kiểm trên trường tổng; vi phạm trong elip mặt f ⇒ λ_fold của f; vi phạm chỉ do liquify tay ⇒ dab bị kẹp (§6).

## 5. Giữ nhận diện (REQ-R05-08)
- `P` = 478 landmark gốc, `Q = f(P)` sau warp (gồm liquify tay trong elip).
- Procrustes similarity: tìm s, R, t tối thiểu `Σ‖P_i − (sRQ_i + t)‖²` (nghiệm đóng SVD, Gower 1975).
- `id_drift = √(mean_i ‖P_i − (sRQ_i + t)‖²) / I`.
- Trần tuyệt đối 0,05 `[ƯỚC LƯỢNG]`; trần level 0 / 0,015 / 0,025 / 0,035 (cho R06 `limit`). Vì Q tuyến tính theo λ khi f xấp xỉ tuyến tính với dịch nhỏ, λ_id tìm bằng nhị phân 10 bước (không cần dạng đóng).
- `asym_pct = 100·abs(mean_{cặp đối xứng trái} ‖d‖ − mean_{phải} ‖d‖)/W` trên các cặp landmark đối xứng (bảng cặp sinh từ canonical model như `landmark-regions.md` §3.3).
- Tùy chọn embedding (REQ-R05-23): crop mặt căn chỉnh 112² trước/sau, cosine; chỉ trong bộ nhớ.

## 6. Liquify tay (REQ-R05-16)
- Lưới `U_m` (W_g × H_g = ⌈cạnh/8⌉), toạ độ chuẩn hóa theo cạnh dài; footprint dab `K(x) = exp(−‖x − x_c‖²/(2(0,45·r_b)²))` cắt tại r_b; áp lực `p' = p/100`.
  - **Push:** `U_m += p'·0,5·K·Δm` (Δm = dịch chuột từ dab trước, chuẩn hóa) — lưu ý U_m là dịch **ngược** nên dấu theo quy ước b = v + U.
  - **Pucker / Bloat:** `U_m += ∓p'·0,05·K·(x − x_c)` (pucker kéo nguồn ra xa ⇒ vùng co lại).
  - **Reconstruct:** `U_m ← U_m·(1 − p'·0,35·K)`.
- Sau mỗi dab: kẹp `‖U_m‖ ≤ 0,15·cạnh ngắn`; kiểm det J cục bộ (vùng dab ± 2 ô) — vi phạm ⇒ giảm biên độ dab đó (nhị phân 6 bước).
- Lưu: f16 lượng tử 1/64 px chuẩn hóa ×(cạnh dài/1024), zstd level 3, base64url; ≤ 1 MiB (cảnh báo 0,75 MiB).
- Kết hợp: `b(v) = b_faces(b_manual(v))` với `b_manual(v) = v + U_m(v)` (song tuyến trên U_m).

## 7. Đường thẳng nền (REQ-R05-12..14)
- Ảnh analysis A01 (độ chói), cắt theo bbox vùng ảnh hưởng (‖u‖ > 0,25 px full-res, giãn 0,1·W); loại pixel `person` ≥ 0,5 (M04 `person` khi có, M05 khi không) giãn 3 px.
- Canny (σ = 1,4 px analysis, ngưỡng trễ theo phân vị gradient 80/95 %) → Hough xác suất (ρ 1 px, θ 0,5°, đoạn ≥ max(0,15·W; 40 px), khe ≤ 3 px) → gộp đoạn cộng tuyến (Δθ ≤ 1°, khoảng cách ≤ 2 px). Hiện thực trong crate dự án hoặc crate license cho phép sau `cargo deny check`; **không** dùng mã LSD tham chiếu (AGPL).
- Độ cong: 32 điểm đều trên đoạn → `f` thuận (gồm liquify tay) → khớp TLS → `bend = max khoảng cách ⟂` × (độ phân giải export / analysis). Đoạn "cong" khi `bend > max(2 px; 0,004·độ dài export)`.
- `protect_lines`: `ω(v) = max_đoạn (1 − smoothstep(0,5; 1,0; dist(v, đoạn)/(0,04·W)))·(1 − person(v))`; `u ← u·(1 − ω)` trước §4.
- Cache theo (khóa A01, khóa mask person); không phụ thuộc tham số liquify.

## 8. Tile & đa mặt
- Halo tile = ⌈max‖u‖_px⌉ + 3. Trường mỗi mặt độc lập (lưới riêng); tổng trường = Σ trường mặt (falloff riêng) — kiểm §4 trên tổng.
- Thứ tự giải tất định: mặt theo `face_id` tăng dần.
