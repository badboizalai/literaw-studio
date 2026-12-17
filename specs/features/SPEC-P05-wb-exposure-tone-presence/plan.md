---
id: PLAN-P05
spec: SPEC-P05
status: Draft
version: 0.1
---
# Kế hoạch kỹ thuật — SPEC-P05 WB, Exposure, Tone, Presence, DRT v1

## 1. Kiểm tra hiến chương
| Điều | Đáp ứng |
|---|---|
| 4.1 Float tuyến tính scene-referred | WB/exposure nhân tuyến tính; tone/presence tính trên log2 luminance rồi áp **hệ số** lên RGB tuyến tính; DRT chỉ ở N18. |
| 4.2 CPU reference | Mọi node/hàm có bản CPU f32 (`literaw-core`, `literaw-color::drt`); GPU so CPU (MT-1). |
| 4.3 Không clip ngầm | Không kẹp giá trị > 1; gain tone kẹp [2⁻⁸, 2⁸] có tài liệu; HL reconstruct chỉ tăng kênh clip. |
| 4.4 Test trước | Mỗi task có TC viết trước (unit/property/golden). |
| 8.1 / 9 Clean-room | darktable filmic/sigmoid/AgX, "inpaint opposed", RawTherapee, RapidRAW: **LEARN-only** (đọc manual/blog/bài báo, quan sát hành vi); không mở mã GPL. Thuật toán nền từ bài báo công khai (§9). |
| 12 Bảo mật | IPC `dev_wb_pick` kiểm toạ độ/bán kính; không đọc ngoài ảnh. |

## 2. White balance (N05)
### 2.1 Vị trí mã
- `crates/literaw-core/src/nodes/wb.rs` — `resolve_wb(&Wb, &RawMeta, &CameraColorModel, auto_cache) -> WbResolved{mul:[f32;3], temp_k, tint, source}`.
- `crates/literaw-color/src/cct.rs` (P04 T-P04-02) — `xy_from_cct_duv`, `cct_duv_from_xy`.
- `crates/literaw-core/src/stats/awb.rs` — auto WB; `crates/literaw-app/src/develop/wb_commands.rs` — IPC.

### 2.2 Temp/tint → multipliers (REQ-P05-02)
```
Duv      = −tint / 3000                         // tint ∈ [−150,150] ⇒ Duv ∈ [−0,05; 0,05]; tint > 0 = magenta (dưới locus)
xy       = xy_from_cct_duv(T, Duv)              // P04: locus Planck (CIE 15:2018, c2 = 1,4388e-2 m·K) + pháp tuyến Duv
XYZ_w    = (x/y, 1, (1−x−y)/y)
CN_raw   = CM(T) · XYZ_w                        // CM nội suy mired tại T (P04 REQ-P04-04); LibRaw 1-illuminant: cam_xyz
CN       = CN_raw / CN_raw.G                    // chuẩn hóa G = 1
m        = (1/CN.R, 1, 1/CN.B)
```
Tính chất: T tăng ⇒ nguồn sáng xanh hơn ⇒ CN.B tăng ⇒ m_B giảm ⇒ ảnh ấm hơn (TC-UNIT-COLOR-002). Camera ảo D55 (CM sao cho CM·XYZ(D55) = (1,1,1)) ⇒ T = 5500 (CCT D55 ≈ 5503 K, Duv ≈ +0,003): kiểm m ≈ 1 ± 1e-3 tại (5503 K, Duv D55); TC-UNIT-COLOR-001 dùng camera ảo dựng theo `xy_from_cct_duv(5500, 0)` để có identity ± 1e-4.

### 2.3 Multipliers → temp/tint (REQ-P05-03, -04, -06)
```
CN   = (1/m_R, 1, 1/m_B)
xy   = neutral_to_xy(CN)      // P04 REQ-P04-05: lặp điểm bất động trên T (nội suy CM theo CCT của xy hiện tại), ≤ 30 vòng
(T, Duv) = cct_duv_from_xy(xy) // Ohno 2014 (tam giác/parabol trên bảng locus 1 K-mired), độ chính xác ≤ 1 K
tint = round(−3000 · Duv), temp_k = round_to(T, 50)  // kẹp [2000, 50000] × [−150, 150]
```

### 2.4 Auto WB — shades-of-gray (REQ-P05-05; Finlayson & Trezzi 2004)
Trên ảnh L3 đầu ra N04 (camera-native) nhân `wb_as_shot` (để loại trừ theo hue có nghĩa):
```
loại pixel: A ≠ 0 (clip) ; Y_b < 2⁻⁸·p99(Y_b) ; chroma_b ở top 5% ; w_skin(Oklab(cam_to_work·x)) > 0,5
w(x)  = 1 cho pixel giữ lại
e_c   = ( Σ w·x_c⁶ / Σ w )^(1/6)        // p = 6; tổng f64, thứ tự cố định (deterministic)
CN    = CN_as_shot ⊙ (e / e_G)           // e là neutral dư trong không gian đã cân bằng as-shot
m     = 1/CN ; (temp, tint) = §2.3 rồi kẹp; lưu `AutoWbCache[n04_key_L3] = (m, temp, tint)`
```
Đánh giá: sai số góc `ang = acos(ê·ĝ/(|ê||ĝ|))` trên SYN-WB (median ≤ 3°, max ≤ 8°).

### 2.5 Eyedropper & slider (REQ-P05-06, FR-021)
- `dev_wb_pick(sessionId, x, y, radius=2)`: (x, y) toạ độ ảnh gốc (đã qua geometry ngược — P10 cung cấp `map_view_to_source`), đọc L0 hoặc L1 của N04 cache (camera-native), trung bình ô (2r+1)² trên pixel A = 0 và Y > 2⁻¹⁰; < 50% pixel hợp lệ ⇒ `E_INVALID_ARG`. CN = mean/mean.G → §2.3 → patch `{wb:{mode:"picker",temp_k,tint}}` + cờ `clamped`.
- Sai số eyedropper do làm tròn temp 50 K/tint 1: ΔE00 xám ≤ ~0,6 (≪ 2).
- Slider Nhiệt độ (đề xuất cho U-spec): vị trí p ∈ [0,1] ↦ mired μ tuyến tính từng đoạn: p ∈ [0; 0,8] ↦ μ ∈ [500; 83,33] (2000–12000 K), p ∈ [0,8; 1] ↦ μ ∈ [83,33; 20] (12000–50000 K); T = 10⁶/μ làm tròn 50 K. Lerp Amount (REQ-P05-22): `μ = (1−a)·μ₀ + a·μ₁`.
- Preset (UI): Daylight 5500/0 · Cloudy 6500/+10 · Shade 7500/+10 · Tungsten 2850/0 · Fluorescent 3800/+21 · Flash 5500/0 (provisional, Q-P05-05).

## 3. Highlight reconstruction — giai đoạn H trong N04 (REQ-P05-09)
Không gian: camera-native **nhân wb_ref (as-shot)** (trước bước chia trong finalize của P03), mức clip kênh c: `L_c = 0,995·wb_ref[c]` (đã chuẩn hóa white = 1 trước WB). Bit clip từ kênh A (R=1, G=2, B=4 — P03).

**clip:** `x'_c = min(x_c, L_min)` với `L_min = min_c L_c` cho pixel có A ≠ 0 → vùng clip thành trắng trung tính (sau as-shot). Pixel A = 0: không đổi.

**opposed** (thiết kế riêng của LiteRAW; ý tưởng "dùng kênh đối diện chưa clip" được mô tả công khai trong manual darktable — LEARN-only, không đọc mã):
1. **Trường sắc độ vòng biên** (ở 1/4 độ phân giải L0, toàn ảnh): với pixel A = 0 và `Ȳ = mean(x)` ∈ [0,25·L_min, L_min]: `c = x / Ȳ` (vec3), trọng số `ω = smoothstep(0,25, 0,9, Ȳ/L_min)`; pixel khác ω = 0. Lưu `(ω·c, ω)` (RGBA f32).
2. **Push-pull** (Gortler et al. 1996): *pull*: `v_{j+1} = ¼·Σ_{2×2} v_j` (cộng cả thành phần ω) tới mức 1×1; *push* từ thô về mịn: `ω̃_j = min(v_j.ω, 1)`, `ĉ_j = (v_j.rgb / max(v_j.ω, 1e-8))·ω̃_j + ↑bilinear(ĉ_{j+1})·(1 − ω̃_j)`; mức thô nhất: `ĉ_J = v_J.rgb / v_J.ω` (không có pixel vòng biên ⇒ ĉ = (1,1,1)). Kết quả `ĉ(x)` xác định mọi nơi = sắc độ của vùng chưa clip lân cận, lan mượt.
3. **Áp** (full-res, theo tile): với pixel A ≠ 0, tập kênh chưa clip U, kênh clip K, `ĉ` lấy mẫu bilinear:
```
nếu U ≠ ∅:  s = Σ_{u∈U} x_u / Σ_{u∈U} ĉ_u
nếu U = ∅:  s = max_c ( x_c / ĉ_c )
x'_c = x_c                         (c ∈ U)          // bit-identical
x'_c = min( max(x_c, s·ĉ_c), 8·L_c )  (c ∈ K)       // chỉ tăng, ≤ +3 EV
blend biên: α = smoothstep(0,95, 1,0, max_{c∈K} x_c / L_c);  x'' = x + α·(x' − x)
```
Tile: trường ĉ toàn ảnh (1/4 res, RGBA16F ≈ 12 MB với 24MP) dựng một lần cho mỗi khóa N04; tile áp chỉ cần lấy mẫu → tile = full (bit). Bộ nhớ tạm push-pull ≤ 1,33 × 1,5 MP × 16 B = 32 MB.

## 4. Tone vùng — N08 (REQ-P05-10..15)
### 4.1 Đại lượng
```
g  = 0,1845 ;  Y = 0,2627 R + 0,6780 G + 0,0593 B          // Rec.2020 (working)
ℓ  = log2( max(Y, 2⁻²⁰) / g )                                // EV so với xám
LE = cạnh dài ảnh gốc (px L0); tại level L: kích thước px = 2^L ⇒ r_px(L) = r_rel·LE / 2^L
```
### 4.2 Lớp nền B
- **guided** (fast guided filter tự dẫn — He, Sun, Tang 2010/2013; He & Sun 2015): `r = 0,015·LE`, `ε = 0,25 EV²`, hệ số lấy mẫu `s = 2^⌈log2(max(1, r_px/16))⌉` (để r_s = r_px/s ≤ 16 cho box filter dùng shared memory).
```
I = ↓_s(ℓ) (box s×s)       μ = box_r_s(I)   σ² = box_r_s(I²) − μ²
a = σ² / (σ² + ε)          b = (1 − a)·μ
ā = box_r_s(a)             b̄ = box_r_s(b)
B(x) = ↑bilinear(ā)(x)·ℓ(x) + ↑bilinear(b̄)(x)
```
  Biên 6 EV trong cửa sổ: σ² ≈ 9 ⇒ a ≈ 0,97 (nền bám biên ⇒ ít halo); chi tiết 0,2 EV: a ≈ 0,14 (bị làm mượt).
- **llf** (Fast Local Laplacian — Paris, Hasinoff, Kautz 2011; Aubry et al. 2014): xem §4.5.

### 4.3 Ánh xạ slider → EV (REQ-P05-10, -11)
`ss(a,b,x)` = smoothstep Hermite chuẩn (0 ở a, 1 ở b).
| Slider (−100..100) | Biên độ | Hàm trọng số | Áp lên | Độ dốc tối thiểu (riêng lẻ) |
|---|---|---|---|---|
| highlights h | `A_h = 1,5·h/100` EV | `w_h(B) = ss(−1, 3, B)` | nền B | 1 − 1,5·0,375 = 0,44 |
| shadows s | `A_s = 2,0·s/100` EV | `w_s(B) = 1 − ss(−5, 0, B)` | nền B | 1 − 2·0,3 = 0,40 |
| whites w | `A_w = 1,0·w/100` EV | `w_w(ℓ) = ss(2, 7, ℓ)` | điểm | 0,70 |
| blacks b | `A_b = 1,5·b/100` EV | `w_b(ℓ) = 1 − ss(−8, −3, ℓ)` | điểm | 0,55 |
| contrast c | `κ = 0,5·c/100` | `φ(u) = 1 − ss(2, 6, u)` | điểm, quanh xám | 0,50 |

```
Δ_hs(B) = A_h·w_h(B) + A_s·w_s(B)
ℓ1 = ℓ + Δ_hs(B)                                          // guided; llf: ℓ1 = LLF(ℓ; Δ_hs)
ℓ2 = ℓ1 + A_w·w_w(ℓ1) + A_b·w_b(ℓ1)
ℓ3 = ℓ2 + κ·sgn(ℓ2)·Φ(|ℓ2|)
   Φ(u) = u                                  (u ≤ 2)
   Φ(u) = 2 + 4(t − t³ + t⁴/2), t = (u−2)/4  (2 < u < 6)   // ∫φ, liên tục C¹
   Φ(u) = 4                                  (u ≥ 6)
RGB_out = RGB_in · clamp(2^(ℓ3 − ℓ), 2⁻⁸, 2⁸)
```
- Contrast = độ dốc log quanh xám `1 + κ` (0,5–1,5) giảm dần về 1 ngoài ±2…6 EV; ngoài ±6 EV dịch hằng `±4κ` EV ⇒ contrast âm nâng bóng/hạ sáng, dương ngược lại; DRT lo vai/chân (không cần S-curve display-space).
- Kiểm: S +100 tại ℓ = −4: Δ = 2·(1 − ss(−5,0,−4)) = 1,79 EV (≥ 1,5 ✓); tại ℓ = +3: 0 ✓. Tổ hợp xấu nhất (H −100, S +100, blacks +100, contrast −100): cận dưới tích độ dốc ≈ 0,40·0,55·0,5 = 0,11 > 0,1 ✓ (cận thực tế cao hơn vì vùng trọng số không trùng hoàn toàn; property test lưới xác nhận).
- Mọi giá trị provisional — Imaging tinh chỉnh bằng golden + so hành vi tham khảo (LR quan sát được), đóng băng trước Beta (Q-P05-13).

### 4.4 Halo (REQ-P05-15)
SYN-EDGE: nền −4 EV / +2 EV, biên thẳng, tròn (r = 0,1·LE), chéo 30°; đo profile L\* (MT-1) vuông góc biên, mỗi phía: `halo = max_{d∈[2,64] px} |L*(d) − L*_plateau|`, plateau = median L\* ở d ∈ [0,1·LE; 0,15·LE]. Ngưỡng ≤ 3.

### 4.5 Fast LLF (REQ-P05-12)
```
J = ⌊log2(min(W,H)/16)⌋ ; Gaussian pyramid G_j(ℓ) (kernel 5-tap [1 4 6 4 1]/16)
γ_k = −12 + k·22/(K−1), k = 0..K−1, K = 8        // ℓ kẹp [−12, 10]
r(i; γ) = i + Δ_hs(γ)·e^(−(i−γ)²/(2σ_r²)) + Δ_hs(i)·(1 − e^(−(i−γ)²/(2σ_r²))),  σ_r = 1 EV
với mỗi k: R_k = r(ℓ; γ_k); Lap_j(R_k)
L_out_j(x) = Σ_k hat_k(G_j(x)) · Lap_j(R_k)(x)    // hat: nội suy tuyến tính giữa γ lân cận
L_out_J = G_J + Δ_hs(G_J)  ;  ℓ1 = collapse(L_out)
```
Chi tiết cục bộ (|i − γ| ≪ σ_r) nhận offset của nền ⇒ giữ texture; biên lớn nhận Δ của chính nó ⇒ không halo. Bộ nhớ: xử lý tuần tự k (pyramid R_k f16 + tích lũy f32 + G f32) ≈ 1,33·N·10 B ⇒ L2 1,5 MP ≈ 20 MB. Export: mức j ≥ 3 tính toàn ảnh ở 1/8; mức 0–2 theo tile với halo 48 px.

## 5. Presence — N10 (REQ-P05-16, -17)
Thứ tự trong kernel: **dehaze (RGB tuyến tính) → clarity (ℓ) → texture (ℓ)**; áp gain `clamp(2^(ℓ'−ℓ), 2⁻⁴, 2⁴)` sau clarity+texture.

### 5.1 Dehaze (He, Sun, Tang 2009 — dark channel prior)
```
S  = p99,5(Y) trên L3 (≥ 2⁻⁸) ; I = max(RGB, 0) / S
A  = mean(I) trên 0,1% pixel có dark channel lớn nhất (L3); A_c ← clamp(A_c, 0,05, 1)       // cache theo khóa đầu vào
dc(x) = min_{y ∈ Ω_ρ(x)} min_c I_c(y)/A_c ,   ρ = 0,0075·LE
t̂ = guided(dc; guide = Y/S, r = 0,02·LE, ε = 1e-3)        // tuyến tính theo p ⇒ cache hệ số độc lập d
d = dehaze/100
d > 0:  t = max(1 − 0,95·d·t̂, 0,1) ;  J_c = (I_c − A_c)/t + A_c ;  J_c ← max(J_c, 2⁻⁴·I_c)
d < 0:  τ = 1 + 0,5·d ;               J_c = τ·I_c + (1 − τ)·A_c          // thêm màn sương đồng đều màu A (−100 ⇒ 50% sương)
RGB' = J·S
```
### 5.2 Clarity
```
B_c = guided(ℓ; r = 0,025·LE, ε = 0,25)  ;  D_c = ℓ − B_c
m(B_c) = exp(−B_c² / (2·2,5²))                      // midtone quanh xám
k_c = 0,8·c/100 ;  nếu c > 0 và skin_protect: k_c ← k_c·(1 − 0,5·w_skin)
ℓ ← ℓ + k_c·m(B_c)·D_c
```
### 5.3 Texture
```
σ₁ = max(0,5 px, 0,0002·LE/2^L) ; σ₂ = 4σ₁
D_t = G_σ₁ * ℓ − G_σ₂ * ℓ ;  e = 1 / (1 + (D_t / 0,25)²)        // suy giảm biên mạnh
k_t = t/100 (t < 0) ; k_t = 1,5·t/100 (t > 0) ; t > 0 và skin_protect: k_t ← k_t·(1 − 0,5·w_skin)
ℓ ← ℓ + k_t·e·D_t
```
Skin weight tính trên Oklab của pixel **đầu vào N10** (không phụ thuộc hiệu ứng).

## 6. Vibrance / Saturation & trọng số da (REQ-P05-17b; thực thi trong N11 — P07)
```
(L, a, b) = oklab_from_rec2020(rgb)  (P04) ;  C = √(a²+b²), h = atan2(b, a)
Saturation:  C' = C·(1 + s/100)
Vibrance:    C' = C·(1 + v/100 · (1 − min(C/0,25, 1))^1,5 · (1 − 0,8·w_skin))
Thứ tự: vibrance → saturation → (HSL của P07). L, h giữ nguyên.  rgb' = rec2020_from_oklab(L, C'cos h, C'sin h)
w_skin = w_h · w_C · w_L
  w_h = 1 − ss(14°, 34°, |Δh|),  Δh = góc(h − 58°)          // lõi 44–72°, bằng 0 ngoài 24–92°
  w_C = ss(0,015, 0,03, C) · (1 − ss(0,16, 0,22, C))
  w_L = ss(0,25, 0,35, L) · (1 − ss(1,1, 1,3, L))
```
Kiểm FR-025: da C ≈ 0,06–0,10, w_skin ≈ 1 ⇒ vibrance +50: ΔC/C = 0,5·(1−0,4)^1,5·0,2 ≈ 4,6% (≤ 8%) so với saturation +50: 50%. Hằng số band provisional — hiệu chỉnh IMP-COL-008 (60 ảnh, Q-P05-09).

## 7. DRT v1 — output tone transform (REQ-P05-18)
### 7.1 Công thức
```
Inset: M_in = I − diag(s)·(I − 1·wᵀ),  w = (0,2627, 0,6780, 0,0593), s = (0,12, 0,12, 0,12)
       (x_in,c = (1 − s_c)·x_c + s_c·Y ; hàng tổng = 1 ⇒ xám giữ nguyên)
Curve: T(x) = x^c / (x^c + k^c),  x ≥ 0 (x < 0 ⇒ 0),  c = 1,4,  k^c = g^(c−1)·(1 − g),  g = 0,1845  ⇒ T(g) = g
F(x) = M_in⁻¹ · T(M_in · x)             // outset = nghịch đảo inset ⇒ khôi phục bão hòa ở midtone, highlight tiến về trắng
F⁻¹(y) = M_in⁻¹ · T⁻¹(M_in · y),  T⁻¹(y) = k·(y/(1 − y))^(1/c),  y kẹp [0, 1 − 2⁻¹⁰]
```
Giá trị tham chiếu (sRGB 8-bit sau N18, xám): −6 EV → 2 · −4 → 15 · −2 → 50 · 0 → **119** · +1 → 165 · +2 → 205 · +3 → 232 · +4 → 245 · +6 → 254; trắng (1 − 2⁻⁹) ở +7,96 EV. Độ dốc log-log tại xám = c(1 − g) = 1,14.
### 7.2 Tại sao (LEARN-only, không đọc mã)
| Tiêu chí | darktable filmic v6 | darktable sigmoid | AgX (khái niệm T. Sobotka; Blender/dt) | **LiteRAW DRT v1** |
|---|---|---|---|---|
| Họ đường cong | spline đa thức/hữu tỉ, latitude, white/black EV | log-logistic tổng quát (contrast, skew) | log2 encode + sigmoid đa thức | log-logistic 1 tham số (Naka–Rushton 1966) |
| Xử lý màu | norm (max/power/luminance) giữ tỉ lệ | per-channel hoặc RGB ratio | per-channel + inset/outset có xoay primaries | per-channel + inset/outset luminance (không xoay) |
| Khả nghịch giải tích | không dễ | có | có (gần đúng) | **có** (cần cho N06-RGB, N09 encode/decode) |
| Tham số người dùng | nhiều | vài | look | **không** (ổn định cache/golden) |
| License | GPL-3 (LEARN) | GPL-3 (LEARN) | ý tưởng công khai; mã Blender/dt GPL (LEARN) | Công thức sách giáo khoa; tự viết |
Kết luận: per-channel + inset cho highlight tự khử bão hòa về trắng (trời, đèn, da bóng) tránh "notorious six" hue-skew mạnh của per-channel thuần; khả nghịch cho nguồn RGB. Rủi ro: lệch hue da ở vùng sáng → golden skin ΔH ≤ 1° (P04/P07 kiểm).
### 7.3 Uniform
`DrtParams` (128 B, `contracts/tone_uniforms.wgsl`): `m_in`, `m_in_inv` (mat3x3 = 48 B mỗi cái), `curve = (c, k_pow_c, 1/c, k)`, `misc = (g, y_max = 1 − 2⁻¹⁰, version, 0)`. Hằng số tính CPU (f64) từ (c, s, g), không chép tay.

## 8. Auto tone v0 (REQ-P05-19)
Trên L3 đầu ra N07 với `ev = 0` (đã có base_ev), pixel A = 0; trọng số tâm `ω = exp(−r²/(2·0,35²))` (r chuẩn hóa theo nửa đường chéo); khuôn mặt (nếu đã có FD) ×3.
```
p_q = phân vị có trọng số của ℓ ;  ℓ_key = mean_ω(ℓ | p1 ≤ ℓ ≤ p99)
ev  = clamp(−0,85·ℓ_key, −3, 3) ; nếu p99 + ev > 4: ev −= 0,5·(p99 + ev − 4)          // bảo vệ low-key/high-key
(sau ev)  highlights = −clamp(30·(p99.5 − 3,5), 0, 70)
          shadows    =  clamp(20·(−4,5 − p5), 0, 60)
          whites     =  clamp(15·(3,0 − p99.9), −20, 25)
          blacks     = −clamp(10·(p0.5 + 7), 0, 20)
          contrast   =  clamp(10·(5,5 − (p90 − p10)), −30, 30)
làm tròn: ev 0,05; slider số nguyên.  include_wb ⇒ thêm {wb:{mode:"auto"}}.
```
Phân vị tính bằng histogram 1024 bin ℓ ∈ [−16, 12] f64 (deterministic).

## 9. Nguồn thuật toán & license
| Thuật toán | Nguồn | License/tình trạng | Dùng |
|---|---|---|---|
| Locus Planck, CCT/Duv | CIE 15:2018; Ohno 2014 (LEUKOS) | tài liệu công khai | P04 cct.rs |
| Shades-of-gray AWB | Finlayson & Trezzi 2004 (CIC) | bài báo | §2.4 |
| Push-pull inpainting | Gortler et al. 1996 (SIGGRAPH "Lumigraph") | bài báo | §3 |
| "Opposed" HL | manual darktable (mô tả) | GPL code — **LEARN-only** | ý tưởng; thuật toán §3 tự thiết kế |
| Guided filter / fast guided | He, Sun, Tang ECCV 2010/TPAMI 2013; He & Sun 2015 (arXiv) | bài báo; **bằng sáng chế cần tra** (Q-P05-06) | §4.2, §5 |
| Local Laplacian / Fast LLF | Paris et al. 2011; Aubry et al. 2014 (TOG) | bài báo; **cần tra** | §4.5 |
| Dark channel prior | He, Sun, Tang CVPR 2009 | bài báo; **cần tra** | §5.1 |
| Oklab | Ottosson 2020 (blog, MIT ref code — không chép) | công khai | §6 |
| Log-logistic / Naka–Rushton | Naka & Rushton 1966 | sách giáo khoa | §7 |
| filmic / sigmoid / AgX | darktable manual, blog Sobotka | GPL code — **LEARN-only** | §7.2 so sánh |

## 10. GPU — bố cục kernel WGSL
Mặc định `@workgroup_size(16,16)` (256 invocations, giới hạn mặc định wgpu); kernel dùng `var<workgroup>` ≤ 16 KiB. Tất cả f32 tính, RGBA16F lưu, `R32F`/`RG32F` cho ℓ và hệ số.

| Kernel (file) | Node | Workgroup | Shared mem | Vào → Ra |
|---|---|---|---|---|
| `hl/hl_ring.wgsl` | H | 16×16 | — | camera RGBA16F (1/4) → (ω·c, ω) RGBA32F |
| `hl/hl_pull.wgsl`, `hl_push.wgsl` | H | 8×8 | — | pyramid RGBA32F (mỗi mức 1 dispatch) |
| `hl/hl_apply.wgsl` | H | 16×16 | — | tile + ĉ (bilinear) → tile |
| `tone/luma.wgsl` | N08/N10 | 16×16 | — | RGBA16F → ℓ R32F; ↓s (ℓ, ℓ²) RG32F |
| `common/box_h.wgsl` | N08/N10 | 256×1 | (256+32)×8 B = 2,3 KiB | RG32F → RG32F, r ≤ 16 |
| `common/box_v.wgsl` | N08/N10 | 16×16 | (16+32)×16×8 B = 6 KiB | RG32F → RG32F |
| `common/min_h.wgsl`, `min_v.wgsl` | N10 dehaze | 256×1 / 16×16 | ≤ 6 KiB | R32F → R32F (min filter ρ_s ≤ 16) |
| `tone/guided_coef.wgsl` | N08/N10 | 16×16 | — | (μ, σ²) → (a, b) RG32F |
| `tone/tone_apply.wgsl` | N08 | 16×16 | — | RGBA16F + (ā, b̄) bilinear + ToneParams → RGBA16F |
| `tone/llf_*.wgsl` (gauss_down, remap_lap, accum, collapse) | N08 llf | 8×8 | 5-tap apron (12×12×4 B) | pyramids R16F/R32F |
| `presence/gauss_h/v.wgsl` | N10 texture | 256×1 / 16×16 | apron ≤ 32 px (≤ 9 KiB) | R32F |
| `presence/presence_apply.wgsl` | N10 | 16×16 | — | RGBA16F + t̂, B_c, D_t + PresenceParams → RGBA16F |
| `color/vibsat.wgsl` (fn `vibsat_apply`) | N11 (P07) | — (hàm) | — | gọi trong kernel N11 |
| `color/drt.wgsl` (fn `drt_forward/inverse`) | N18, N09, N06-RGB | — (hàm) | — | gọi trong kernel P04/P06 |
| `color/skin.wgsl` (fn `skin_weight`) | N10, N11, M | — | — | |

Specialization bằng `override`: `HAS_DEHAZE`, `HAS_CLARITY`, `HAS_TEXTURE`, `SKIN_PROTECT`, `TONE_METHOD` (bỏ nhánh khi slider = 0). Offset uniform kiểm bằng naga reflect vs `bytemuck` (TC-UNIT-TONE-005).

### 10.1 Pass và chi phí ước tính (24MP)
| Thao tác người dùng | Pass chạy lại (@L2) | Ghi chú |
|---|---|---|
| Kéo temp/tint/exposure | `color_base` (P04) + N08 coef + apply + N10 + … | temp/tint: ℓ đổi ⇒ dựng lại hệ số N08. Exposure-only: ℓ dịch hằng Δ ⇒ a bất biến, b̄' = b̄ + (1 − ā)Δ ⇒ B' = B + Δ chính xác — tái dùng lưới, chỉ cộng Δ (T-P05-11) |
| Kéo highlights/shadows/whites/blacks/contrast (guided) | chỉ `tone_apply` | lưới hệ số cache (§11) |
| Kéo highlights/shadows (llf) | toàn bộ LLF | ngân sách llf |
| Kéo clarity/texture/dehaze | `presence_apply` (+ gauss nếu chưa cache) | hệ số guided/D_t/t̂ cache theo khóa đầu vào |

### 10.2 Bộ nhớ theo tile (512² lõi, L0)
| Node | Halo | Bộ nhớ tile | Toàn ảnh (dùng chung tile) |
|---|---|---|---|
| H (apply) | 1 px (bilinear ĉ) | in/out RGBA16F 2×2,1 MB | ĉ 1/4 res RGBA16F ≈ 12 MB (24MP); tạm push-pull ≤ 32 MB |
| N08 guided | 2·s px (≤ 16) | RGBA16F 2,4 MB ×2 + ℓ 1,2 MB ≈ 6 MB | (ā, b̄) ≤ 1,5 MP × 8 B = 12 MB; tạm dựng ≤ 48 MB |
| N08 llf | 48 px | ≈ 12 MB (mức 0–2, 608²) | mức ≥ 3 (1/8 res) ≈ 6 MB |
| N10 | max(3σ₂, 2s) ≤ 32 px | ≈ 8 MB | clarity (ā,b̄) 12 MB + dehaze t̂ coef 12 MB + A |

## 11. Cache key (bổ sung REQ-P02-12)
- N04 ext (P03) += `hl = {method (off=0, clip=1, opposed=2), hl_impl_version}` — `hl_impl_version` không vào key khi `method = off` (REQ-P02-35); `/exposure/hl_reconstruct` dirty N04 (REQ-P02-36), đổi `exposure.ev` → N04 hit; trường ĉ: `blake3("hlfield" ‖ n04_pre_h_key)`.
- `color_base` (N05+N06+N07, P04) ext += `wb_mul` (bit f32 ×3), `exposure_gain` (bit f32); auto WB: `AutoWbCache[n04_key@L3]`.
- N08: khóa chuẩn P02 (`hash(tone)` ‖ input ‖ roi ‖ level ‖ quality); **lưới hệ số**: `blake3("N08coef" ‖ input_key_fullframe@level ‖ r_rel ‖ ε ‖ s ‖ method)` — không chứa giá trị slider ⇒ kéo slider tone chỉ chạy `tone_apply`.
- N10: `blake3("N10clar" ‖ input_key ‖ …)`, `blake3("N10haze" ‖ input_key ‖ ρ ‖ r)` (t̂ độc lập `d`), `A`/`S` theo input_key@L3.
- DRT: `drt_impl_version = "drt-v1.0"` trộn vào key N18 (P04), N09 (P06), N06-RGB.
- Tham số trung tính ⇒ node passthrough: output key = input key (REQ-P05-21).

## 12. CPU reference
- `literaw-core` f32, tile song song bằng rayon nhưng mỗi pixel độc lập thứ tự; box/min filter CPU dùng tổng chạy f64 theo hàng (tham chiếu chính xác); push-pull/LLF CPU cùng kernel 5-tap; thống kê (AWB, auto tone, A, S) f64 thứ tự cố định.
- So GPU vs CPU bằng MT-1 (P04 `measure::mt1`) + max abs trên ℓ (≤ 1e-3 EV) cho kiểm từng pass.

## 13. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/property | WB temp↔mul, đơn điệu, D55 identity; exposure ×2; tone đơn điệu/identity (proptest lưới 5⁵ + ngẫu nhiên 10⁴); contrast Φ C¹; DRT round-trip; vib/sat; skin weight; offset uniform | TC-UNIT-COLOR-001/002/003/013/014, TC-UNIT-CURVE-012/014/015, TC-UNIT-TONE-001…006, TC-UNIT-WB-001 |
| Golden tổng hợp | SYN-WB (AWB), SYN-HL, SYN-EDGE (halo), SYN-SKIN (vib/skin_protect), SYN-EXP (auto) | TC-GOLD-TONE-001…006 |
| Golden thật | G1/G2/G6 hồi quy theo 04_GOLDEN | TC-GOLD-001…005 |
| Tích hợp | parity CPU/GPU, tile vs full, preview vs export, determinism, NaN | TC-INT-PIPE-003/005/009/011/012/019, TC-INT-TONE-001…004 |
| Perf | criterion Tier A/B/C, e2e slider | TC-PERF-TONE-001…003 |
| Thủ công | AUTO-SET (≥ 50 ảnh, 3 người chấm), review thẩm mỹ DRT/tone (Imaging) | TC-INT-TONE-003 (M) |

## 14. Rollout
- S2: DRT v1 CPU+WGSL (mở khóa P04 N18/MT-1), WB temp/tint + as_shot, exposure (fused), HL clip.
- S4: N08 guided, tone mapping slider, IPC wb_info/pick, vib/sat fn (P07 lắp), IMP-GPU-008.
- S5: HL opposed, N10 (IMP-GPU-010), LLF (IMP-GPU-009), auto WB/tone (IMP-PIPE-008), perf Tier C.
- S8: hiệu chỉnh skin band (IMP-COL-008), đóng băng DRT/hệ số (Q-P05-13).

## 15. Rủi ro & spike
- Spike S-P05-1 (0,5 ngày): guided vs LLF trên SYN-EDGE + 10 ảnh G2 — halo, thời gian Tier B/C → xác nhận Q-P05-10.
- Spike S-P05-2 (0,5 ngày): tune c/s DRT + biên độ slider so tham chiếu hành vi (ảnh JPEG camera, LR quan sát) — chỉ ghi số liệu, không chép đường cong.
- Box filter shared-memory với r_s ≤ 16 có thể nghẽn trên Tier C → phương án: tổng chạy theo hàng (1 invocation/hàng).
- Fast LLF K = 8 có thể gây gợn ở gradient mịn → K = 12 khi Export (đổi khóa).

## 2. Thiết kế — ánh xạ template
Thiết kế được trình bày theo từng node/thuật toán ở các mục §2–§13 phía trên (xem mục lục `##`); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 3. Contracts — ánh xạ template
Contracts nằm trong thư mục `contracts/` của spec này (xem spec.md §7 Dữ liệu & hợp đồng) và các mục kernel/cache key phía trên.

## 4. Chiến lược kiểm thử — ánh xạ template
Xem mục «13. Chiến lược kiểm thử» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 5. Rollout — ánh xạ template
Xem mục «14. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «15. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
