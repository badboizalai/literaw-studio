# Toán màu mắt/răng/môi — SPEC-R04

| Mục | Nội dung |
|---|---|
| Mục đích | Định nghĩa duy nhất cho thống kê vùng, phép biến đổi Oklab, soft-clip, gamut mapping, **trần cứng** (đo Lab D50) và `FeatureMetrics` của R04 |
| Chủ sở hữu | SPEC-R04; dùng chung định nghĩa của `SPEC-R01/contracts/skin-common.md` (Oklab/CIELAB, `NG_σ`, `smoothstep`, MAD, giao thức Monk) |
| Trạng thái | Draft — hệ số đánh dấu `[ƯỚC LƯỢNG]` hiệu chỉnh bằng BAP; trần cứng §5 chỉ đổi qua CHG |

## 1. Ký hiệu
- Oklab `(L, a, b)`, `C = √(a² + b²)`, `h = atan2(b, a)`; đo trong CIELAB D50: `L*, a*, b*, C*ab, h_ab`.
- Quan hệ dùng để đặt trần trong Oklab (chính xác cho màu trung tính, sai số < 0,6 L* với C*ab ≤ 15 — kiểm bằng TC-UNIT-FEAT-004): `L* ≈ 116·L − 16` ⇒ L* 92 ↔ L = 0,931; ΔL* 12 ↔ ΔL = 0,103; ΔL* 10 ↔ 0,086; ΔL* 8 ↔ 0,069. **Chấp nhận/kiểm thử luôn đo trong Lab D50** (DEC-073).
- `SC(x; k, c) = x` nếu x ≤ k; ngược lại `k + (c − k)·tanh((x − k)/(c − k))` — soft-clip liên tục C¹, luôn < c.
- `IOD` = khoảng cách tâm hai mống mắt của mặt (px ở mức render ℓ, `IOD(ℓ) = IOD(L0)/2^ℓ`).
- Thống kê vùng X trên mask α (pixel α ≥ 0,5): `x̃ = median`, `σ̂_x = 1,4826·MAD`, `p_k` = phân vị k (histogram 4096 bin, tất định).

## 2. Thống kê (tính một lần — DEC-045)
- ROI mắt = bbox(`eye_l` ∪ `eye_r`) giãn 0,3·IOD; ROI miệng = bbox(`lips_outer`) giãn 0,2·IOD; resample về cạnh dài ≤ 512 px.
- Lưu cache: `{L̃, ã, b̃, C̃, σ̂_a, σ̂_d, p97_L}` cho lòng trắng, mống mắt, răng, môi; plane V (độ "đường" mạch) f16; khóa = (khóa A04 mask, `face_id`, khóa đầu vào N15 ở mức đó, `impl_version`) — không gồm tham số slider.

## 3. Phép biến đổi
### 3.1 Lòng trắng (`brighten` b, s = b/100) — REQ-R04-03
1. Trọng số `w = α_sclera · (1 − w_cl)`, `w_cl = smoothstep(p97, p99,5; L)` (catchlight, phản chiếu kính).
2. `L1 = L·2^(0,2·s)` (≈ +0,6 EV: L Oklab ∝ Y^(1/3)).
3. `L2 = min(SC(L1; 0,900; 0,931), L + 0,103·s)`.
4. `C_fl = max(0,006; 0,35·C̃)`; nếu C > C_fl: `C2 = C_fl + (C − C_fl)·(1 − 0,5·s)`; h giữ nguyên.
5. Ghi `L' = L + w·(L2 − L)`, `C' = C + w·(C2 − C)`.
- Vì sao không tham chiếu da: lòng trắng ở người da sẫm thường sáng hơn da nhiều; trần theo da sẽ vô hiệu tính năng với Monk 8–10 (bất công). Trần chỉ theo chính lòng trắng + tuyệt đối.
### 3.2 Mống mắt (cùng s) — REQ-R04-04
1. ρ = khoảng cách tới tâm mống mắt / bán kính (`iris_*` của M03); `w = α_iris·(1 − smoothstep(0,30; 0,45; ρ))·(1 − w_cl)`.
2. `L2 = SC(L·2^(0,12·s·λ); 0,85; 0,931)`; a, b không đổi.
3. λ ∈ (0, 1]: lớn nhất sao cho `median(L*_sclera_out) − median(L*_iris_out) ≥ 0,85·(median(L*_sclera_in) − median(L*_iris_in))` — giải trên thống kê histogram (tìm nhị phân 10 bước), tính cùng lúc với §2.
### 3.3 Khử mạch đỏ (`vessel` v) — REQ-R04-05
- `V` = max qua σ ∈ {0,012; 0,025}·IOD của độ "đường" Frangi trên kênh a (trị riêng Hessian λ1 ≤ λ2, đường sáng-trên-a: λ2 < 0; `V = exp(−R_B²/2β²)·(1 − exp(−S²/2c²))`, β = 0,5, c = 0,5·max S), chuẩn hóa [0,1] theo p99 của ROI.
- `w_v = α_sclera·smoothstep(1,0; 2,5; (a − ã)/σ̂_a)·(0,4 + 0,6·V)`.
- `a' = a − 0,8·v'·w_v·(a − ã)`, `b' = b − 0,8·v'·w_v·(b − b̃)`, `L' = L + 0,6·v'·w_v·max(0, L̄_loc − L)`, `L̄_loc = NG_{0,05·IOD}(L; α_sclera)`.
- Hệ số 0,8 ⇒ ≥ 20 % độ đỏ dư còn lại ("để lại chút" — catalog §11).
### 3.4 Làm nét mắt (`detail` d) — REQ-R04-06
- Dải: `eye_l/r` giãn bất đối xứng (0,15·IOD lên trên, 0,05·IOD hướng khác), feather 0,03·IOD.
- `L1 = L + 0,8·(d/100)·(L − G_{0,008·IOD}(L))`; kẹp `[min₅ₓ₅(L) − 0,005; max₅ₓ₅(L) + 0,005]`; a, b không đổi.
### 3.5 Răng (`amount` t, s = t/100) — REQ-R04-08
- Bỏ qua nếu `area(teeth) < 0,05·area(mouth_inner)` hoặc `low_confidence` (REQ-M04-11).
- `w_t = α_teeth_eroded·(1 − smoothstep(ã + 2σ̂_a; ã + 4σ̂_a; a))·(1 − w_cl)`, erode 0,01·IOD.
- `L2 = min(SC(L·2^(0,17·s); 0,88; 0,931), L + 0,086·s)`.
- `b_fl = max(0,006; 0,35·b̃)`; nếu `b̃ > 0,006` và b > b_fl: `b2 = b_fl + (b − b_fl)·(1 − 0,6·s)`; nếu a > 0: `a2 = a·(1 − 0,3·s)`.
- Nhân (phơi sáng) giữ bóng đổ tự nhiên ở khóe miệng (răng trong tối vẫn tối hơn).
### 3.6 Môi (`saturation` σ, `hue` η, `gloss` g) — REQ-R04-10
- `w_lip = α_lip·[pixel ∈ lips_outer ⊕ 0,01·IOD]`.
- `C2 = C·(1 + 0,4·σ/100)`, `h2 = h + 20°·η/100`; `H = smoothstep(0; 2σ̂_d; L − NG_{0,1·IOD}(L; α_lip))`; `L2 = L + 0,08·(g/100)·H·(1 − L)`; `C3 = C2·(1 − 0,5·(g/100)·H)`.
### 3.7 Gamut — REQ-R04-11
- Sau mỗi lớp: nếu `oklab_to_rgb(L', a', b')` có kênh < 0 (working Rec.2020 tuyến tính) → tìm nhị phân 12 bước hệ số k ∈ [0,1] trên chroma (L', h' cố định) cho tới khi mọi kênh ≥ 0. Không kẹp từng kênh (Constitution 4.3).

## 4. Thứ tự & kết hợp
`eye_enhance` (lòng trắng → mống mắt → mạch → detail; mạch tính trên đầu vào lớp, cộng Δ) → `teeth_whiten` → `lip_color`; tất cả sau `skin_tone`, trước R05 (DEC-074). `opacity` nhân vào w. Identity: pixel có `w·|Δ| = 0` giữ bit gốc.

## 5. Bảng trần cứng (đo CIELAB D50 trên pixel α ≥ 0,5 của vùng, ở mọi giá trị slider)
| Vùng | Chỉ số | Trần | Cơ chế bảo đảm | Nguồn |
|---|---|---|---|---|
| Lòng trắng | L*₉₅ sau | ≤ 92 | SC c = 0,931 | 05_RETOUCH §7 "eye white cap" |
| Lòng trắng | ΔL* trung bình | ≤ +12 | min(…, L + 0,103·s) | 05_RETOUCH §4 |
| Lòng trắng | C*ab trung bình sau | ≥ max(2; 0,35·C*ab trước) | sàn C_fl | chống "trắng xám/zombie" |
| Lòng trắng | Độ đỏ dư còn lại | ≥ 20 % | hệ số 0,8 | catalog §11 |
| Mống mắt | ΔL* trung bình | ≤ +8 | SC + λ | chống "mắt đèn pin" |
| Mống mắt | Δa*, Δb* | 0 (≤ 1e-6 Oklab) | không đổi a, b | Concept §4.1 trục D |
| Mống mắt | tương phản sclera–iris | ≥ 0,85 × trước | λ | chống "mắt đèn pin" |
| Răng | L*₉₅ sau | ≤ 92 | SC c = 0,931 | BR-013 |
| Răng | ΔL* trung bình | ≤ +10 | min(…, L + 0,086·s) | 05_RETOUCH §4 (≤ +8 Oklab·100) |
| Răng | b* trung bình sau | ≥ max(3; 0,35·b* trước) khi b* trước > 3 | sàn b_fl | catalog "giữ chút ngà", chống "răng xanh" |
| Răng | h_ab trung bình | ∈ [60°; 105°] khi C*ab ≥ 3 | không đổi hue | red-flag 04_GOLDEN |
| Môi | rò ngoài viền | ≤ 1 % diện tích môi | `lips_outer ⊕ 0,01·IOD` | FR-101 |
| Môi | chroma / hue | ×[0,6; 1,4] / ±20° | miền slider | FR-101 |

## 6. `FeatureMetrics` (mỗi mặt, cho R06) — REQ-R04-14
| Trường | Định nghĩa | Dùng bởi |
|---|---|---|
| `sclera_l_star` [trước, sau] | trung bình L* lòng trắng | R06 G-12 (đề xuất) |
| `sclera_dl_star`, `sclera_c_ratio` | ΔL* trung bình; C*ab sau/trước | G-12, báo cáo |
| `redness_reduction` | 1 − (độ đỏ dư sau / trước) trên `w_v > 0,5` | báo cáo, bias |
| `iris_dl_star`, `iris_contrast_ratio` | ΔL* mống mắt; tương phản sau/trước | G-12 |
| `teeth_l_star` [trước, sau], `teeth_l95` | L* trung bình; L*₉₅ sau | G-12 (FR-100) |
| `teeth_b_star` [trước, sau], `yellow_reduction` | b*; 1 − b*sau/b*trước | G-12, bias |
| `teeth_vs_sclera_dl` | L*răng − L*lòng trắng (sau), None nếu thiếu một vùng | G-12 thông tin (Q5) |
| `lip_dh`, `lip_c_ratio` | Δh_ab, C*ab sau/trước | báo cáo |
| `cap_hits` | `sclera_l_max`, `sclera_c_floor`, `iris_contrast`, `teeth_l_max`, `teeth_b_floor`, `gamut` khi cơ chế kích hoạt trên > 5 % pixel vùng | UI "đã chạm trần", R06 |
| `skipped` | `teeth_not_visible`, `ai_low_confidence`, `face_profile` | UI |
- Tính ở crop mặt thang chuẩn (W_f = 384 px như TRS), debounce 150 ms, độc lập zoom.

## 7. IPC (mở rộng `SPEC-R01/contracts/ipc-retouch-skin.md`)
- `ret_layer_upsert.layer.type` thêm `eye_enhance`, `teeth_whiten`, `lip_color`; params theo `eye_mouth.schema.json`; sai → `E_INVALID_ARG` (DEC-011 `common.error.invalid_arg`).
- `ret_apply_auto` tạo thêm lớp R04 theo §6.1 spec; `skipped[].reason` thêm `teeth_not_visible`, `face_profile`.
- `ret_get_metrics` thêm `features: FeatureMetrics[]`.

## 8. Dữ liệu tổng hợp (tất định từ seed, không ảnh người)
- **SYN-EYE**: hai elip mắt; lòng trắng L* {60, 75, 88}, C*ab {4, 8, 12}, nhiễu hồng nhẹ; mạch đỏ = đường cong Bézier rộng 0,01·IOD, Δa* = 8; mống mắt nâu/xanh/rất tối; catchlight đĩa L* 98; mask golden.
- **SYN-TEETH**: khoang miệng, 6–8 "răng" bo tròn L* {70, 80, 88}, b* {8, 15, 25} + một bộ b* = −1; lợi a* cao; mask golden.
- **SYN-LIP**: hai polygon môi, màu đỏ/hồng/nâu, highlight dải ngang.
- Thư mục `crates/literaw-golden/fixtures/syn_features/`.
