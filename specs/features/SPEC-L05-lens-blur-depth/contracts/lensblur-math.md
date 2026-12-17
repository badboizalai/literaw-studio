# SPEC-L05 — Toán lens blur (DRAFT)

Mọi phép tính trong linear Rec.2020 scene-referred, f32 (DEC-019). Toạ độ px là không gian N15B (trước N17 geometry). Hằng số `[ƯỚC LƯỢNG]` chốt sau spike T-L05-02.

## 1. Vòng tán xạ (CoC)
- a = `amount`/100, w = `focal_range`/100, `r_max = 0,025 · L` với L = cạnh dài ảnh **đang render** (preview hoặc export) `[ƯỚC LƯỢNG]` ⇒ CoC tỉ lệ theo độ phân giải (DEC-124 (đề xuất)).
- `δ(x) = max(0, |D(x) − D_f| − w/2)`; `c(x) = r_max · a · min(1, δ(x)/(1 − w/2))` (w < 1; w = 1 ⇒ c ≡ 0).
- Lấy cảm hứng từ thấu kính mỏng (c tỉ lệ |1/z − 1/z_f|) với D là độ sâu nghịch đảo tương đối; không mô phỏng tiêu cự/khẩu độ thật.
- `feather_px` (0..8 px @ cạnh dài 6000, tỉ lệ theo L): làm mềm `D` bằng Gaussian có chuẩn hóa trên biên chủ thể trước khi tính c.

## 2. Phân lớp
- K = 8 lớp theo c: biên `e_k = r_max·a·(k/K)^1,5` (dày hơn ở c nhỏ), lớp 0 = {c ≤ 0,5 px} (nét, không làm mờ).
- Bán kính đại diện lớp k: `r_k` = trung điểm [e_{k−1}, e_k]. Thứ tự sâu: lớp có D trung vị lớn hơn = xa hơn; pixel trước mặt phẳng nét (D < D_f) và sau (D > D_f) thuộc hai họ lớp riêng (trước/sau), tổng ≤ 2K − 1 lớp hoạt động.
- Thuộc lớp mềm: `α_k(x)` = trọng số tam giác theo c giữa hai lớp kề (tổng = 1).

## 3. Tích chập chuẩn hóa & hợp lớp
- Với lớp k: `β_k(x) = Σ_{j: j cùng hoặc xa hơn k} α_j(x)` (pixel xa hơn được phép "chảy" vào vùng hở; pixel gần hơn **không**).
- `C_k = K_{r_k} * (β_k · I)`, `A_k = K_{r_k} * β_k`; màu lớp `I_k = C_k / A_k` khi `A_k ≥ 1e-3`.
- Độ phủ lớp: `O_k = K_{r_k} * α_k` (biên lớp gần cũng mờ → viền chủ thể mờ khi chủ thể ngoài nét).
- Hợp từ xa → gần: `out = I_far`; với mỗi lớp gần hơn: `out = O_k·I_k + (1 − O_k)·out` (Porter–Duff "over"). Lớp 0 (nét) hợp cuối với `O_0 = α_0` (không làm mờ) ⇒ pixel chủ thể không nhận màu nền và ngược lại.

## 4. Lấp vùng hở (pull-push, không inpainting)
Cho pixel có `A_k < 1e-3`: pyramid 2× trên (C_k, A_k): pull = tổng 2×2 có trọng số A; push = nâng mẫu song tuyến tầng thô cho pixel còn thiếu, `I = (C + (1 − A_n)·C_up)/(A + (1 − A_n)·A_up)` với A_n = min(1, A/1e-3). Tối đa log2(cạnh) tầng; tất định. Chỉ dùng pixel nền đã có — không sinh nội dung (BLK-012, DEC-064).

## 5. Kernel khẩu độ & highlight
- `circle`: đĩa bán kính r, biên làm mềm 1 px (smoothstep), chuẩn hóa tổng = 1.
- `blades`: đa giác đều n cánh, nội tiếp đường tròn r, xoay `blade_rotation`; biên làm mềm 1 px; chuẩn hóa tổng = 1.
- r > 16 px: thực hiện trên mip ½/¼ (r/2, r/4) rồi nâng mẫu song tuyến (ngưỡng chốt sau spike).
- Highlight: Y = luminance tuyến tính Rec.2020; T = `highlight_threshold` ánh xạ [0,100] → [0,5; 4,0] (log); `g = 1 + 3·(highlight_boost/100)` (≤ 4); `I' = I · (1 + (g − 1)·max(0, Y − T)/max(Y, 1e-6))` chỉ trên pixel có c > 0,5 px. Không kẹp giá trị > 1.

## 6. Chỉ số chất lượng viền (cho TC-GOLD-LBL-001/005)
- **Chủ thể giữ nét:** ΔE00 giữa đầu vào và đầu ra trên {α_s ≥ 0,98, c ≤ 0,5 px} ≤ 0,5.
- **Lan màu:** trên dải nền {0 < dist(x, chủ thể) ≤ r_max}, ΔE00 giữa đầu ra và tham chiếu "nền thuần" (render cùng cảnh SYN-DOF không có chủ thể) p95 ≤ 2.
- **Lỗi viền (ảnh thật):** ảnh tính là lỗi khi người chấm (2 người, độc lập) đánh dấu quầng/khuyết dài > 5 % chu vi chủ thể; dùng cho tỉ lệ theo nhóm Monk.

## 7. Preview, tile, tất định
- Preview: render ở độ phân giải preview với r_max theo L preview; export: theo L export ⇒ cùng hình học tương đối.
- Tile: halo = ⌈r_max⌉ + 2 px (cộng bán kính feather); pull-push trên tile dùng pyramid toàn cục 1/8 (P11 `GlobalPasses`) cho tầng thô để không lệch biên tile.
- Cùng đầu vào + bản đồ độ sâu cache ⇒ bit-identical (không RNG, thứ tự cộng cố định).
