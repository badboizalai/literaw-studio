# Toán học hiệu ứng N16 — SPEC-L03

Hợp đồng v1 (CHG-0092). RGB float linear Rec.2020 scene-referred (DEC-019). `Y = 0,2627 R + 0,6780 G + 0,0593 B`. Dùng `literaw_color::curvespace` với cùng `DRT_V1` P05/P06 cho CPU và GPU. Π/Π⁻¹ là `encode`/`decode` RGB cùng `Residual` (`s`, `r`); Ψ/Ψ⁻¹ là `perceptual_luma`/`perceptual_luma_inv` (khi ghi Ψ(Y), dùng độ sáng tuyến tính vô hướng Y). Đặt `Y_max = Ψ⁻¹(1)` ở đầu miền bão hòa của Ψ.

## 1. Thứ tự và bỏ qua

```text
x0 = đầu ra N15
x1 = glow(x0)
x2 = halation(x1; trường tính từ x0)
x3 = vignette(x2)
x4 = grain(x3)
```

Mỗi amount bằng 0 ⇒ bước tương ứng trả thẳng đầu vào. Khi tất cả bằng 0, trả cùng handle trước khi tạo lưới, chuẩn bị pass hay làm sạch dữ liệu. Khi N16 hoạt động, thành phần RGB NaN/Inf chuyển thành 0 trước xử lý và ở kết quả sinh ra; chỉ đếm nội bộ. Hai trường toàn cục dùng đúng cùng `x0` ở L3, gồm toàn bộ node đã chạy trước N16.

## 2. Bản đồ tọa độ `ViewCoordMap`

- `v` là tâm pixel trong V ở L0 trước resize xuất; `(W_V, H_V)` lấy từ `GeomMap.out_size` của bản đồ L0 trước resize, `D_V = max(W_V, H_V)`.
- N16 chạy ở S. Từ tọa độ tile, cộng gốc ROI, đưa tâm pixel về S ở L0 theo tỉ lệ level. Dùng `GeomMap::source_to_view` của P10 (kênh G) trên lưới đều 129 × 129 toàn miền S, lưu RG32F và nội suy bilinear. Lưới và bộ nhớ đệm dùng tọa độ toàn ảnh.
- Lưới đạt ≤ 0,5 px L0 trên fixture crop lệch tâm/xoay/distortion `|k1| ≤ 0,1` (TC-UNIT-FX-003). Nếu ánh xạ lưới không hợp lệ hoặc không đạt sai số trong miền kiểm tra, dùng ánh xạ chính xác CPU cho phần phụ thuộc V. Nếu chính `source_to_view` trả `None` cho pixel, bỏ qua vignette và grain tại điểm đó.
- `u = 2·(v − center_V)/(W_V,H_V)`. Điểm hợp lệ ngoài crop vẫn dùng tọa độ này. Key lưới dựa trên kích thước S/V, hướng hiệu lực, crop, phép phối cảnh và distortion thực đã resolve ở L0.

## 3. Bright-pass soft-knee (bloom)

```text
Y_t = Ψ⁻¹(glow.threshold/100); k = 0,5·Y_t + 1e-6
soft = clamp(Y(x0) − Y_t + k, 0, 2k)² / (4k)
w = max(soft, Y(x0) − Y_t) / max(Y(x0), 1e-6)
b = x0 · w
```

## 4. Glow / bloom / Orton (pass toàn cục, REQ-P11-15)

- Tính trên `x0` L3 toàn khung. σ_g = D_V·(0,002 + 0,05·radius/100) px L0; σ pass = σ_g/8.
- Gaussian pyramid: xuống mẫu ×2 (lọc 13-tap) tới khi σ còn lại ≤ 2 px, Gaussian tách lớp ở mức đó, rồi lên mẫu bilinear với trọng số chuẩn hóa. Kiểm tổng năng lượng và đuôi quầng trên fixture xung (AC-L03-05).
- `bloom`: `x1 = x0 + 0,6·(amount/100)·up(blur(b))`.
- `orton`: `o = up(blur(x0))`; lấy `(q0, residual) = encode(x0)` và `(qo, _) = encode(o)`. Từng kênh dưới 1 dùng `q1 = q0 + (1 − q0)·β·clamp(qo, 0, 1)` với `β = 0,5·amount/100`. Giải mã `q1` cùng residual của `x0` theo P06. Phần q0 tại hoặc trên 1 giữ nguyên. Ghi đếm cờ clamp của P06 khi có; kiểm glow HDR qua AC-L03-01/05.
- `up()` lấy mẫu bilinear từ L3 vào tọa độ S chuẩn hóa gồm gốc tile. Dùng đúng cùng field cho preview và export.

## 5. Halation

```text
Y_h = Ψ⁻¹(0,80)
e = max(0, Y(x0) − Y_h)                         // vô hướng, L3
σ_h = D_V·(0,001 + 0,02·radius/100)             // px L0
E = gauss_trunc3σ(e, σ_h/8)                     // tách lớp; cắt theo trục, tổng trọng số = 1
c_h = (1,00, 0,35, 0,08) / Y((1,00, 0,35, 0,08))
x2 = x1 + 1,5·(amount/100)·c_h·up(E)
```

Mỗi trục có hỗ trợ hữu hạn. Nếu khoảng cách max hai trục tới mọi texel `e > 0` vượt `3σ_h/8 + 2` texel L3, `up(E)` bằng 0 đúng và trả trực tiếp `x1` (kể cả bit dấu của 0). Biên 2 texel bao gồm nội suy và làm tròn kernel.

## 6. Grain (CHG-0101, `impl_version = 2`)

Trường chuẩn lấy mẫu tại L0:

```text
c = D_V·1,5e-4·2^(size/25)              // px L0; size 25 ⇒ 3e-4·D_V
r = roughness/100
w_o ∝ (0,25 + 0,75·r)^o, o = 0,1,2
N_o(v) = valuenoise(v/(c·2^-o), seed XOR (o·0x68E31DA4))
valuenoise(q, s): i = floor(q), t = fract(q); lấy giá trị tại 4 góc h = gauss(pcg3d(i.x, i.y, s));
                  nội suy tách theo hai trục với quintic 6t⁵ − 15t⁴ + 10t³
gauss(h) = (u0 + u1 + u2 + u3 − 2)·√3   // u0..u2 = hx, hy, hz chia 2³²; u3 = (hx XOR hy XOR hz) chia 2³²
n₀ = min(1, c)·Σ w_o·N_o                // bỏ octave nếu c·2^-o < 0,5 px L0
y = Ψ(Y(x3)); g = clamp(4y(1 − y), 0,15, 1)
A = 0,10·amount/100; δ = A·g·n₀
```

- Chuẩn hóa `Σw_o² = 1` trên octave còn lại. Chuẩn hóa value noise theo kỳ vọng phương sai do nội suy: chia cho `∫₀¹ [(1−s(t))² + s(t)²] dt` với s là quintic (hai trục cho bình phương kỳ vọng phương sai một trục). Khóa hằng chuẩn hóa trong CPU và WGSL; TC-UNIT-FX-004 kiểm σ, TC-UNIT-FX-006 kiểm tự tương quan. Khi không còn octave hoặc δ = 0, trả thẳng `x3`.
- Nếu `Y ≥ ε = 2⁻¹⁶`: `Y' = Ψ⁻¹(clamp(y + δ, 0, 1)) + max(0, Y − Y_max)`, rồi `G(x3,v) = x3·Y'/Y`. Nếu `Y < ε`: `G(x3,v)` cộng cùng lượng `Ψ⁻¹(max(0, 0,15·A·n₀))` vào ba kênh. Ở xám trung tính `y = 0,5`, khi giữ đủ octave, amount 50 cho σ(Ψ) = 0,05.
- `pcg3d` (Jarzynski & Olano 2020) cập nhật theo thứ tự `v = v*1664525u + 1013904223u; v.x += v.y*v.z; v.y += v.z*v.x; v.z += v.x*v.y; v ^= v >> 16u; v.x += v.y*v.z; v.y += v.z*v.x; v.z += v.x*v.y;` trên u32 wrapping. Tọa độ lưới nguyên có dấu chuyển bit i32 → u32, giữ nguyên quanh gốc.
- Seed mặc định đọc 8 ký tự hex cuối của `b3:<32 hex>` P01 theo thứ tự số hex, XOR `0x9E3779B9`. Seed khác 0 đã lưu thắng giá trị mặc định. Không trộn virtual copy ID hoặc thời gian. Nếu nguồn trùng 32 bit thì có thể trùng field; ngưỡng tương quan chéo đo trên fixture có seed khác.

Lọc footprint trên RGB tuyến tính:

- Gọi `l = 2^level`, `p = max(l, 1/s)`, `s` là tỉ lệ kích thước đích so với V L0 (preview lấy `s = 1`). N16 trả `x3 + Σᵢⱼ aᵢaⱼ[G(x3, v + (dᵢ,dⱼ)) − x3]`. Mọi tap dùng cùng màu `x3` của pixel đang xử lý, cùng seed và tọa độ V toàn ảnh. Với `p = 1` lấy trực tiếp `G(x3, v)`.
- Với preview `p = l` và `p ≤ 16`, lấy tâm của `l × l` pixel L0 trên footprint, trọng số đều. Phép lấy trung bình này tác động lên phần hạt tuyến tính sau khi áp Ψ⁻¹.
- Với thu nhỏ `l < p < 16`, trộn hai box chuẩn hóa theo mỗi trục. Bề rộng trong `n = l + 2 floor((p − l)/2)`, bề rộng ngoài `n + 2`, cùng tâm và bước tap 1 px L0. Trọng số box ngoài `t = (p² − n²)/((n+2)² − n²)`. Phương sai của box rời rạc bề rộng `n` là `(n² − 1)/12`. Phép trộn khớp mômen bậc hai của footprint nơi Lanczos-3 có đáp ứng tần số thấp phẳng gần 1. Ở export 50 % từ L0, nhân một trục là `[1/8, 3/4, 1/8]`.
- Với `p ≥ 16`, dùng lưới điểm giữa 16 × 16, bước `p/16` và trọng số đều. N17 tiếp tục resample ảnh, dùng Lanczos-3 cho export thu nhỏ. Nhân lọc N16 được resolve riêng từ kích thước đích và level, thay cho hệ số `grain_kappa` theo footprint trong bản phác thảo uniform ban đầu.

## 7. Vignette

```text
ρ = roundness/100
ρ ≥ 0: q = 2; (s_x,s_y) = lerp((1,1), (W_V,H_V)/D_V, ρ)
ρ < 0: q = 2 + 6|ρ|; (s_x,s_y) = (1,1)
d = (|u_x·s_x|^q + |u_y·s_y|^q)^(1/q)
m = 0,35 + 0,9·midpoint/100; w = 0,05 + 1,15·feather/100
t = clamp((d − m)/w, 0, 1); f = t³(t(6t − 15) + 10)
a = amount/100
G = 2^(2af); nếu a < 0: G = lerp(G, 1, (highlights/100)·smoothstep(0,6, 1,0, Ψ(Y(x2))))
x3 = x2·G
```

## 8. Bất biến kiểm thử v1

| Bất biến | TC |
|---|---|
| Bỏ N16 khi neutral, xử lý NaN/Inf khi hoạt động, giữ highlight scene-referred | TC-UNIT-FX-001, TC-UNIT-FX-002 |
| Crop/đổi distortion, lưới, vignette | TC-UNIT-FX-003, TC-GOLD-FX-001 |
| σ, tự tương quan, seed/virtual copy, adapter ±1 LSB, phổ preview/export | TC-UNIT-FX-004, TC-UNIT-FX-005, TC-UNIT-FX-006, TC-GOLD-FX-002 |
| Năng lượng bloom, Orton HDR, 16-bit gradient | TC-UNIT-FX-007, TC-GOLD-FX-003 |
| Halation có hỗ trợ hữu hạn | TC-UNIT-FX-008, TC-GOLD-FX-004 |

Công thức rays và leak thuộc phạm vi hoãn. DEC-093 giữ vị trí hai bước giữa halation và vignette; chưa cấp phát field hoặc uniform cho chúng ở v1.
