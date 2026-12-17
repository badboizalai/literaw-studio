# Toán học hiệu ứng N16 — SPEC-L03 (tham chiếu CPU)

Status: Draft · Mọi phép tính f32 trên RGB linear Rec.2020 scene-referred (DEC-019). `Y = 0,2627 R + 0,6780 G + 0,0593 B` (hệ số Rec.2020). `Π`/`Π⁻¹` = `curvespace::{encode, decode}` của SPEC-P06 (REQ-P06-01), mở rộng tuyến tính khi > 1. Hằng đánh dấu **[ƯỚC LƯỢNG]** chờ hiệu chỉnh (spec §9 Q1). Ký hiệu: `D_V` cạnh dài khung V ở L0 (px), `v` tọa độ pixel trong V (px L0), `u ∈ [−1, 1]²` V chuẩn hóa quanh tâm crop, `p` kích thước điểm ảnh render (px L0, = 1 ở L0, = 2^k ở level k, ×1/tỉ lệ khi export resize).

## 1. Thứ tự & bỏ qua
```
x0 = N15 output
x1 = glow(x0)        // nếu glow.amount > 0
x2 = halation(x1)    // nếu halation.amount > 0
x3 = rays(x2)        // nếu rays.amount > 0
x4 = leak(x3)        // nếu leak.amount > 0 và texture có
x5 = vignette(x4)    // nếu vignette.amount ≠ 0
x6 = grain(x5)       // nếu grain.amount > 0
```
Mọi amount = 0 ⇒ N16 không chạy (pass-through, REQ-L03-02). Mặt nạ bright-pass cho glow/halation/rays tính trên **x0** (đầu vào N16), không trên kết quả hiệu ứng trước, để các hiệu ứng ánh sáng độc lập và cộng được (tránh glow-của-halation).

## 2. Bản đồ tọa độ `ViewCoordMap`
- Lưới 129 × 129 điểm đều trên miền pixel N16 (khung C/O trước resample), mỗi điểm `GeomMap::map_source_to_view` → (v_x, v_y) px L0 khung V; lưu texture RG32F; tra bilinear. Dựng lại khi `geometry.*`, `lens.distortion`, orientation, kích thước đổi (≈ 17 ms CPU, cache).
- `u = 2·(v − center_V)/(W_V, H_V)`; điểm ngoài crop có |u| > 1 (vẫn tính, bị N17 cắt).
- Kiểm: sai số so với ánh xạ chính xác ≤ 0,5 px L0 trên toàn khung với distortion |k1| ≤ 0,1 (TC-UNIT-FX-003).
- Điểm nguồn rays: `(rays.x, rays.y)` khung O chuẩn hóa theo cạnh dài (DEC-061) → pixel miền N16 qua `GeomMap` (O→C).

## 3. Bright-pass soft-knee (glow, rays)
```
Y_t = Π⁻¹(threshold/100);  k = 0,5·Y_t + 1e-6
soft = clamp(Y − Y_t + k, 0, 2k)² / (4k)
w = max(soft, Y − Y_t) / max(Y, 1e-6)
b = x0 · w            // RGB, giữ màu nguồn sáng
```

## 4. Glow / bloom (pass toàn cục, REQ-P11-15)
- Tính trên ảnh x0 1/8 res của `GlobalPasses` (cùng dữ liệu cho preview và export).
- σ_g (px L0) = D_V·(0,002 + 0,05·radius/100); σ ở pass = σ_g/8.
- Blur Gaussian xấp xỉ bằng pyramid: xuống mẫu ×2 (lọc 13-tap) tới khi σ còn lại ≤ 2 px, Gaussian tách lớp ở mức đó, lên mẫu bilinear cộng dồn có trọng số chuẩn hóa; sai số so với Gaussian chính xác ≤ 2 % năng lượng (TC-UNIT-FX-007).
- `bloom`: `x1 = x0 + 0,6·(amount/100)·up(blur(b))` [ƯỚC LƯỢNG 0,6].
- `orton`: `o = up(blur(x0))`; trong Π từng kênh: `y1 = 1 − (1 − y0)(1 − β·Π(o))` với β = 0,5·amount/100; trả về Π⁻¹.
- `up()` = bilinear từ 1/8 res lên miền N16 theo tọa độ chuẩn hóa (dùng chung preview/export).

## 5. Halation
```
Y_h = Π⁻¹(halation.threshold/100)
e = max(0, Y(x0) − Y_h)                 // vô hướng, pass 1/8 res
σ_h = D_V·(0,001 + 0,02·radius/100)      // px L0
E = gauss_trunc3σ(e, σ_h/8)              // nhân cắt tại 3σ, chuẩn hóa tổng = 1
c_h = (1,00, 0,35, 0,08) / Y((1,00, 0,35, 0,08))   [ƯỚC LƯỢNG]
x2 = x1 + 1,5·(amount/100)·c_h·up(E)     [ƯỚC LƯỢNG 1,5]
```
Hỗ trợ hữu hạn: `up(E) = 0` chính xác khi pixel cách mọi `e > 0` hơn 3σ_h + 2 px pass (nhân cắt + 1 px bilinear + 1 px làm tròn) ⇒ phép cộng 0 giữ bit (REQ-L03-12). Pass dùng phép cộng float không kết hợp lại thứ tự để đảm bảo 0 chính xác.

## 6. Grain
```
c  = D_V · 1,5e-4 · 2^(size/25)          // px L0; size 25 ⇒ 3e-4·D_V
r  = roughness/100
w_o ∝ (0,25 + 0,75 r)^o, o = 0,1,2; Σ w_o² = 1      // σ(n) = 1 khi các octave độc lập
N_o(v) = valuenoise(v / (c·2^-o), seed ⊕ (o·0x68E31DA4))
valuenoise(q, s): i = floor(q), t = fract(q); 4 góc h = gauss(pcg3d(i.x, i.y, s)); nội suy quintic 6t⁵ − 15t⁴ + 10t³
gauss(h) = (u0 + u1 + u2 + u3 − 2)·√3   // h = pcg3d(...) = (hx, hy, hz); u0..u2 = h{x,y,z}/2³², u3 = (hx ⊕ hy ⊕ hz)/2³²; Irwin–Hall 4, σ = 1
// chuẩn hóa thêm hệ số 1/σ_vn bù phương sai giảm do nội suy quintic (σ_vn đo một lần, hằng trong code)
κ = min(1, c/p);   octave o bỏ nếu c·2^-o < p/2 (trọng số còn lại chuẩn hóa lại để giữ phổ dải thấp)
n = κ · Σ w_o N_o
y = Π(Y(x5));  g = clamp(4y(1 − y), 0,15, 1) nếu y ≤ 1, 0,15 nếu y > 1
A = 0,10 · amount/100    [ƯỚC LƯỢNG]
y' = y + A·g·n
x6 = x5 · Π⁻¹(y')/max(Y, ε)   nếu Y ≥ ε = 2^-16
x6 = x5 + max(0, Π⁻¹(0,15·A·n)) (cả 3 kênh)   nếu Y < ε
```
- `pcg3d` (Jarzynski & Olano 2020): `v = v*1664525u + 1013904223u; v.x += v.y*v.z; v.y += v.z*v.x; v.z += v.x*v.y; v ^= v >> 16u; v.x += v.y*v.z; v.y += v.z*v.x; v.z += v.x*v.y;` trên u32 (wrapping) — CPU và WGSL cho bit giống nhau.
- Tọa độ lưới `i` là số nguyên có dấu (i32 → u32 bitcast) để không đối xứng quanh 0; v tính ở px L0 trong V ⇒ cùng hạt ở mọi tile/level (chỉ κ khác).
- Seed: `effects.grain.seed ≠ 0` ? seed : `low32(fast_hash) ^ 0x9E3779B9`.

## 7. Vignette
```
ρ = roundness/100
nếu ρ ≥ 0: q = 2;  s_x = lerp(1, a_x, ρ), s_y = lerp(1, a_y, ρ) với (a_x, a_y) = (W_V, H_V)/max(W_V, H_V)
nếu ρ < 0: q = 2 + 6|ρ|; s = (1, 1)
d = (|u_x s_x|^q + |u_y s_y|^q)^(1/q)
m = 0,35 + 0,9·midpoint/100;  w = 0,05 + 1,15·feather/100     [ƯỚC LƯỢNG]
t = clamp((d − m)/w, 0, 1);  f = t³(t(6t − 15) + 10)            // smootherstep
a = amount/100
exposure: G = 2^(2 a f);  nếu a < 0: G = lerp(G, 1, (highlights/100)·smoothstep(0,6, 1,0, Π(Y)));  x5 = x4·G
paint:    trong Π từng kênh: y5 = lerp(y4, a<0 ? 0 : 1, 0,8·|a|·f)
```

## 8. Light rays (pass toàn cục)
```
m = Y-bright-pass(x0, rays.threshold) dạng RGB b (mục 3), 1/8 res
s = nguồn (miền pass), L = length/100, δ = 0,90 + 0,099·decay/100, N = 48
R(x) = (1/Z) Σ_{i=0}^{N−1} δ^i · b(s + (x − s)(1 − L·i/N)),  Z = Σ δ^i
x3 = x2 + (amount/100)·up(R)
```
Lấy mẫu b bilinear clamp; N cố định mọi level/Tier (preview ≡ export).

## 9. Light leak
```
uv = V chuẩn hóa [0,1]² → xoay(rotation) → lật(flip) → (uv − 0,5)/scale + 0,5 − offset/2
T = sample_bilinear_clamp(texture, uv)          // linear Rec.2020
α = amount/100
screen: y4 = 1 − (1 − y3)(1 − α·Π(T)) từng kênh trong Π  (y3 > 1 giữ nguyên phần vượt: áp trên min(y3,1) rồi cộng lại phần dư)
add:    x4 = x3 + α·T
```

## 10. Bất biến kiểm thử
| Bất biến | TC |
|---|---|
| amount = 0 ⇒ bit-identical | TC-UNIT-FX-001 |
| Không NaN; không kẹp > 1 | TC-UNIT-FX-002 |
| σ grain theo công thức ±5 %; tự tương quan < 0,02 | TC-UNIT-FX-004, TC-UNIT-FX-006 |
| GPU = CPU ±1 LSB cho grain (hàm băm số nguyên) | TC-UNIT-FX-005 |
| Halation hỗ trợ hữu hạn | TC-UNIT-FX-008 |
| Pyramid ≈ Gaussian ≤ 2 % năng lượng | TC-UNIT-FX-007 |
