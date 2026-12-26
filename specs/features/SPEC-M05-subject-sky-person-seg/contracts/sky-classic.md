# Thuật toán cổ điển `classic_sky` và `classic_focus_saliency` — SPEC-M05

| Mục | Nội dung |
|---|---|
| Mục đích | Đặc tả hành vi đủ để hiện thực clean-room (Constitution 9) và kiểm thử tất định |
| Nguồn công khai | Shen, Y. & Wang, Q. (2013) "Sky Region Detection in a Single Image for Autonomous Ground Robot Navigation" (IJARS) — ước lượng đường biên trời theo cột bằng ngưỡng gradient tối ưu hàm tách; Otsu (1979); Oklab (Ottosson 2020); joint bilateral của M01/M04 |
| Trạng thái | Approved (CHG-0074), `A05.impl_version = 1` |

## 1. Đầu vào chung
Ảnh analysis A01 (sRGB8, cạnh dài 2048, M03 REQ-M03-02) → Oklab f32 `(L,a,b)`; `C = √(a²+b²)`. Thu nhỏ ×1/2 (box 2×2) cho bước 2–4 (`W2×H2`). Phép tính pixel f32; tổng và hiệp phương sai dùng thứ tự khối cố định (§4).

## 2. `classic_sky`
1. **Gradient:** Sobel trên L (×1/2), `G = √(Gx²+Gy²)`.
2. **Biên trời theo cột:** với ngưỡng `t` trên lưới `t_k = t_min + k·Δ` (`t_min = 0,01`, `t_max = 0,30`, 30 bước): `b_t(x)` = hàng đầu tiên từ trên xuống có `G > t` (không có → `H2`). Với mỗi t: tập trời `Ω_s = {(x,y): y < b_t(x)}`, đất `Ω_g` phần còn lại; hàm mục tiêu `J(t) = 1 / (γ·|Σ_s| + |Σ_g| + γ·λ1_s + λ1_g)` với Σ = hiệp phương sai (L,a,b), λ1 = trị riêng lớn nhất, `γ = 2`. Chọn `t* = argmax J` (hòa → t nhỏ hơn). Làm mượt `b(x)` bằng median 9 cột.
3. **Kiểm tra có trời:** không có trời nếu `mean_x b(x) < 0,03·H2` hoặc `mean_L(Ω_s) < 0,25` mà không phải cảnh đêm (`mean_L(ảnh) < 0,15` → nhánh đêm: hạ yêu cầu L, chỉ dùng kết cấu) → mask rỗng, `confidence = 0`, `lowConfidence = true`.
4. **Mô hình màu:** GMM 3 thành phần (EM 10 vòng, khởi tạo k-means++ với seed cố định 0x5EED, hiệp phương sai full có regularization) cho trời trên mẫu `Ω_s` bỏ dải 3 px sát biên; GMM 3 thành phần cho đất trên `Ω_g`. `ℓ(p) = log p_s(p) − log p_g(p)`.
5. **Xác suất:** `P = σ(ℓ/2) · T(p) · S(p)` với kết cấu `T = 1 − smoothstep(0,02, 0,08, std_L 5×5)` và tiên nghiệm không gian `S = 1` nếu `y < b(x)`, ngược lại `S = 0,6` khi pixel liên thông (4-hướng, qua pixel có `P_raw = σ(ℓ/2)·T(p) ≥ 0,8`) với vùng trên biên ("lỗ trời giữa tán cây"), còn lại `S = 0,05`.
6. **Tinh:** joint bilateral của M04 (guide Oklab A01, `σ_s = 8 px @2048` đổi theo độ phân giải mask, `SIGMA_R` của M04); nhị phân hóa mềm `α = smoothstep(0,35, 0,65, P_refined)`.
7. **Confidence:** `conf = clamp(0,5·J_norm + 0,3·(1 − frac_biên_bất_định) + 0,2·(1 − var_b/var_max), 0, 1)`; `< 0,6` → `lowConfidence`.

## 3. `classic_focus_saliency`
1. **Độ nét:** năng lượng Laplacian `F_s = |∇²(G_σs * L)|` ở σ ∈ {1, 2, 4} px, chuẩn hóa chia ước lượng nhiễu `σ_n = 1,4826·median(|∇²L|)`; `F = max_s F_s / σ_n`, box 15×15, chuẩn hóa về [0,1] theo p99.
2. **Tương phản màu:** màu nền `μ_bg` = trung vị Oklab dải biên 5 % quanh ảnh; `K = ‖Oklab(p) − μ_bg‖ / p99`.
3. **Tiên nghiệm trung tâm:** `Z = exp(−((x−0,5)² + (y−0,5)²)/(2·0,25²))` (toạ độ chuẩn hóa).
4. `Sal = (0,5·F + 0,3·K + 0,2·Z)`; ngưỡng Otsu; giữ thành phần liên thông lớn nhất có tâm trong 80 % giữa ảnh; lấp lỗ < 2 % diện tích thành phần; joint bilateral của M04 (guide Oklab A01, `σ_s = 12 px @2048` đổi theo độ phân giải mask, `SIGMA_R` của M04).
5. `confidence = min(0,6, tách Otsu η)` — luôn ≤ 0,6 (REQ-M05-05).

## 4. Tất định & kiểm thử
- Không đa luồng phụ thuộc thứ tự: rayon chỉ dùng cho phép map theo hàng, rút gọn (tổng, hiệp phương sai) dùng f64 theo khối cố định ⇒ bit-identical bất kể số luồng (TC-UNIT-SEG-001).
- Cảnh không có mẫu trời/đất hợp lệ trả mask rỗng và confidence 0. Bản đồ saliency hằng hoặc p99 bằng 0 cho thành phần tương ứng bằng 0. Fixture tổng hợp: gradient trời + đường chân trời răng cưa + "cây" kết cấu cao có lỗ (TC-UNIT-SEG-003).
