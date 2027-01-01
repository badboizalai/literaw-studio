# Toán warp — SPEC-R05

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa duy nhất cho hệ toạ độ mặt, TPS ngược, lưới & falloff, nội suy, chống gập, giữ nhận diện, đường thẳng nền, liquify tay, resample |
| Chủ sở hữu | SPEC-R05 (R06 chỉ đọc số đo) |
| Trạng thái | Approved (CHG-0089, sửa theo CHG-0093, CHG-0098 và CHG-0102) — hằng số khởi đầu `[ƯỚC LƯỢNG]` kiểm chứng ở spike T-R05-02 và BAP |

## 1. Hệ toạ độ mặt
- Landmark M03 ở analysis space (khung O chuẩn hóa `[0, 1]²`, `SPEC-M03` Q8) → pixel N15 (khung S mức ℓ): `p = GeomMap::oriented_to_source(p_analysis) / 2^ℓ` (theo tỉ lệ tầng pyramid thực của P11, khớp `CoordMap` của M01 ở `crates/literaw-core/src/mask/coord.rs`). Mọi phép dưới đây trong pixel N15 mức ℓ; hằng số viết theo `W` = `face_w`, `H` = `face_h`, `I` = `IOD` (đã quy về mức ℓ).
- `c` = trọng tâm `face_oval`; `x̂ = (iris_left − iris_right)/‖·‖` (từ `IRIS_RIGHT_CENTER` tới `IRIS_LEFT_CENTER`, trái/phải theo chủ thể); `ŷ = rot90(x̂)` đổi dấu sao cho `ŷ·(chin_tip − c) > 0`.
- Toạ độ mặt `(ξ, η) = ((p − c)·x̂ / W, (p − c)·ŷ / H)`. Elip ảnh hưởng: `r(v) = √((ξ/1,1)² + (η/0,9)²)`.
- Lưới: 65×65 nút đều trên hộp `ξ ∈ [−1,1; 1,1]`, `η ∈ [−0,9; 0,9]` (xoay theo x̂) — số nút cố định ⇒ độc lập độ phân giải.

## 2. TPS ngược (Bookstein 1989; làm trơn Wahba 1990)
- Cặp điều khiển: nguồn `p_i` (landmark gốc), đích `q_i = p_i + d_i` (`liquify-models.md` §3); neo: landmark điều khiển không bị chọn (d = 0) + 24 điểm đều trên elip r = 0,95 (d = 0).
- Ta cần ánh xạ ngược `b: đích → nguồn` nên giải với vai trò hoán đổi (điều khiển q_i → p_i).
- Toạ độ `z = (v − c)/W`, `z_i = (q_i − c)/W`, hạt nhân `U(r) = r²·ln r` (`U(0) = 0`):
  - `b(v) − v = a_0 + a_1·z_x + a_2·z_y + Σ k_i·U(‖z − z_i‖)`, hệ số theo px.
  - `[K + 1e-4·I, P; Pᵀ, 0]·[k; a] = [p − q; 0]`, `K_ij = U(‖z_i − z_j‖)`, hàng `P_i = (1, z_i,x, z_i,y)`. Hệ số 1e-4 có đơn vị W².
- **Phương án thay thế** (chỉ khi T-R05-07 đo TPS > 3 ms): MLS similarity (Schaefer, McPhail & Warren 2006), `w_i = 1/(‖q_i − v‖² + ε)²`, ε = (0,002·W)².
  - `q* = Σ w_i q_i / Σ w_i`, `p* = Σ w_i p_i / Σ w_i`, `q̂_i = q_i − q*`, `p̂_i = p_i − p*`, `x⊥ = (−x_y, x_x)`.
  - `A_i = w_i · [q̂_i ; −q̂_i⊥] · [(v − q*) ; −(v − q*)⊥]ᵀ`, `μ_s = Σ w_i ‖q̂_i‖²`, `b(v) = Σ_i p̂_i · A_i / μ_s + p*`.
- Giá trị nút trước nội suy là `(b(v) − v)·φ(r(v))`, `φ(r) = 1 − smoothstep(0,75; 1,0; r)`; giá trị nút bằng 0 khi r ≥ 1.
- Tính bằng f64 trên CPU (mỗi nút độc lập ⇒ tất định); kết quả lưu f32.
- **Thuận** (cho số đo): `f(p)` = nghiệm `v` của `v + u(v) = p`, với `u` là trường áp lên ảnh (§3), gồm falloff, trọng số biên elip, λ và `protect_lines`. Newton từ `v = p`, dừng khi sai số < 1e-6 px. Chỉ định nghĩa khi §4 đạt; dùng cho 478 landmark và mẫu đường thẳng.

## 3. Nội suy & lấy mẫu
- Lọc trước (prefilter) lưới thành hệ số B-spline lập phương đều `S(v)` (C²); biên tự nhiên: hệ số ngoài lưới `c₋₁ = 2c₀ − c₁`.
- Theo CHG-0102, trường pixel là `u(v) = w(r(v))·S(v)`, với `t = clamp(32·(1 − r), 0, 1)` và `w(r) = t³·(10 − 15t + 6t²)`. Nội suy đúng nút khi `r ≤ 1 − 1/32`, chuyển tiếp C² về 0 trong dải `1 − 1/32 ≤ r ≤ 1`, bằng 0 khi `r ≥ 1`. CPU, WGSL, số đo, chặn tile, halo và export dùng cùng trường này.
- Lấy mẫu ảnh tại `b(v) = v + u(v)`: export/render dừng = Lanczos2 tách được, kết quả kẹp vào [min, max] của 4 mẫu song tuyến gần nhất (chống ringing quanh mi/tóc); khi kéo = song tuyến. Làm việc trên linear Rec.2020 D65 (N15).
- Pixel có `u = 0` (ngoài mọi elip và không có liquify tay) giữ bit gốc.

## 4. Chống gập (REQ-R05-07)
- Jacobian của b từ đạo hàm giải tích của trường (§3), quy về pixel, trên lưới mịn gấp 4 (257×257 điểm, gồm cả nút): `J = I + w·∂S/∂v + S⊗∇w`; điều kiện `det J ∈ [0,25; 4]`.
- Vi phạm ⇒ λ_fold = max λ ∈ [0, 1] (nhị phân 10 bước) sao cho trường từ dịch `λ·d_i` thỏa; mỗi bước giải lại lưới và kiểm lại 257² điểm; áp cho mọi d của mặt (giữ tỉ lệ giữa các slider).
- λ_fold và λ_id (§5) tìm trong cùng một lần nhị phân: mỗi bước kiểm det J trước, chỉ đo `id_drift` khi không gập. `limited` ghi mọi điều kiện đã loại ít nhất một bước.
- Với trường tổng nhiều mặt + liquify tay: kiểm trên trường tổng; vi phạm trong elip mặt f ⇒ λ_fold của f; vi phạm chỉ do liquify tay ⇒ dab bị kẹp (§6).

## 5. Giữ nhận diện (REQ-R05-08, DEC-081)
- `P` = 478 landmark gốc, `Q = f(P)` sau warp (gồm liquify tay trong elip).
- Procrustes similarity: tìm s, R, t tối thiểu `Σ‖P_i − (sRQ_i + t)‖²` (nghiệm đóng SVD, Gower 1975).
- `id_drift = √(mean_i ‖P_i − (sRQ_i + t)‖²) / I`.
- Trần tuyệt đối 0,05 (DEC-081); trần level 0 / 0,015 / 0,025 / 0,035 (cho R06 `limit` và G-13). Vì Q gần tuyến tính theo λ với dịch nhỏ, λ_id tìm bằng nhị phân 10 bước.
- `asym_pct = 100·abs(mean_{cặp đối xứng trái} ‖d‖ − mean_{phải} ‖d‖)/W` trên các cặp landmark đối xứng (bảng cặp sinh từ `canonical_face_model` như `landmark-regions.md` §3).
- Tùy chọn embedding (REQ-R05-23): hoãn sau v1 (Q2); v1 trả `embed_sim = None`.

## 6. Liquify tay (REQ-R05-16)
- Lưới `U_m` (W_g × H_g = ⌈cạnh/8⌉), toạ độ chuẩn hóa theo cạnh dài; footprint dab `K(x) = exp(−‖x − x_c‖²/(2(0,45·r_b)²))` cắt tại r_b; áp lực `p' = p/100`.
- Quy ước ánh xạ ngược `b_manual(v) = v + U_m(v)` (đích → nguồn):
  - **Push:** `U_m -= p'·0,5·K·Δm` (Δm = dịch chuột từ dab trước, chuẩn hóa; đẩy nội dung theo `+Δm` lấy mẫu từ `v − Δm`).
  - **Pucker / Bloat:** `U_m += ±p'·0,05·K·(x − x_c)` (`+` cho Pucker: kéo điểm lấy mẫu ra xa tâm ⇒ vùng co lại; `−` cho Bloat: kéo điểm lấy mẫu lại gần tâm ⇒ vùng phình ra).
  - **Reconstruct:** `U_m ← U_m·(1 − p'·0,35·K)`.
- Sau mỗi dab: kẹp `‖U_m‖ ≤ 0,15·cạnh ngắn`; kiểm det J cục bộ (vùng dab ± 2 ô) — vi phạm ⇒ giảm biên độ dab đó (nhị phân 6 bước).
- Lưu: f16 lượng tử 1/64 px chuẩn hóa ×(cạnh dài/1024), zstd level 3, base64url; ≤ 1 MiB (cảnh báo 0,75 MiB).
- Kết hợp: `b(v) = b_faces(b_manual(v))` với `b_manual(v) = v + U_m(v)` (song tuyến trên U_m).

## 7. Đường thẳng nền (REQ-R05-12..14)
- Ảnh analysis A01 (độ chói), cắt theo bbox vùng ảnh hưởng (‖u‖ > 0,25 px full-res, giãn 0,1·W); loại pixel người: khi có `MaskClass::Person` (M04/M05) loại pixel `person ≥ 0,5` giãn 3 px; khi mask `person` chưa khả dụng (cấp Basic/None) loại vùng `face_oval` giãn 0,1·W và dải cổ hình học (cằm → cằm + 0,6·H, rộng 1,1·W) của các mặt đã phát hiện.
- Canny (σ = 1,4 px analysis, ngưỡng trễ theo phân vị gradient 80/95 %) → Hough xác suất (ρ 1 px, θ 0,5°, đoạn ≥ max(0,15·W; 40 px), khe ≤ 3 px) → gộp đoạn cộng tuyến (Δθ ≤ 1°, khoảng cách ≤ 2 px). Hiện thực trong crate dự án hoặc crate license cho phép sau `cargo deny check`; **không** dùng mã LSD tham chiếu (AGPL).
- Độ cong: 32 điểm đều trên đoạn → `f` thuận (§2, gồm liquify tay) → khớp TLS → `bend = max khoảng cách ⟂` × (độ phân giải export / analysis). Đoạn "cong" khi `bend > max(2 px; 0,004·độ dài export)`.
- `protect_lines` (CHG-0098): lấy mẫu mỗi đoạn nền với bước 0,05·W, giữ các điểm có r < 0,95 và `person_excl < 0,5`. Thêm mỗi điểm làm neo `p = q` vào hệ TPS §2 trước khi kiểm §4. Ngưỡng cong ≤ 1 px và mất hiệu ứng đổi rộng mặt ≤ 20 % trên cảnh chấp nhận SYN-LINES.
- Cache theo (khóa A01, khóa mask loại người); không phụ thuộc tham số liquify.

## 8. Tile & đa mặt
- Halo tile = ⌈max‖u‖_px⌉ + 3. Trường mỗi mặt độc lập (lưới riêng); tổng trường = Σ trường mặt (falloff riêng) — kiểm §4 trên tổng.
- Thứ tự giải tất định: mặt theo `face_id` tăng dần.
