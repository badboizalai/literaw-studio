---
id: PLAN-P07
spec: SPEC-P07
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-P07 HSL 8 dải + Color grading (N11, N12)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 4.1 Float tuyến tính scene-referred | Đạt | OkLCh tính từ Rec.2020 linear; Lum = nhân tuyến tính; tint tỉ lệ L ⇒ bất biến phơi sáng. |
| 4.2 CPU reference + golden | Đạt | `literaw-core::nodes::{hsl,grading}` f32; parity MT-1. |
| 4.3 Không clip ngầm | Đạt | Không kẹp kết quả RGB; chỉ `max(0, ·)` cho hệ số chroma (có tài liệu); gamut map ở N18. |
| 7 Thẩm mỹ | Đạt | Không mặc định đổi da; API `skin_shift` cho guardrail R06 (BR-013). |
| 9 Clean-room | Đạt | Hành vi theo manual công khai; Oklab theo Ottosson 2020 (blog); không đọc mã GPL. |
| 10 Test-first | Đạt | proptest phân hoạch/không gập/đơn điệu viết trước. |

## 2. Thiết kế
### 2.1 Vị trí mã
- `crates/literaw-core/src/nodes/hsl/{mod,bands,tat,node}.rs`, `crates/literaw-core/src/nodes/grading/{mod,masks,lerp,node}.rs`.
- `crates/literaw-gpu/shaders/color/{hsl,grading}.wgsl` — hàm gọi trong `color_mega.wgsl` (override `HAS_HSL`, `HAS_VIBSAT`, `HAS_GRADING`).
- `crates/literaw-app/src/develop/color_sample_commands.rs` — IPC (đăng ký vào `crates/literaw-app/src/ipc/commands.rs` và `ipc/mod.rs` qua `collect_commands!`, `DEC-162`; không có `src-tauri/`).

Luồng trong Mega-Pass (thứ tự topo P02 `NodeRegistry`): `… N09 curve_apply → [N10, N10D] → N11 [vibsat_apply (P05) → hsl_apply] → N12 grading_apply → N13 look_apply …` (khi N10/N10D bỏ qua thì N09–N13 gộp cùng Mega-Pass; khi N10/N10D chạy thì Mega-Pass gộp N11–N13). Mỗi bước nhận/trả `vec3<f32>` Rec.2020 linear; chuyển Oklab ↔ Rec.2020 dùng `literaw_color::oklab::OklabWork` (CPU, P04 T-P04-05 đã merge) và `oklab_from_rec2020`/`rec2020_from_oklab` (`color/oklab.wgsl`, P04 T-P04-10; `cbrt` âm = `sign·|x|^(1/3)`).

### 2.2 Tâm dải (REQ-P07-02)
```
H = [0, 30, 60, 120, 180, 240, 270, 300]°  (sRGB HSV, S = V = 1)
c_k = atan2(b, a) của Oklab( M_sRGB→XYZ · srgb_eotf(hsv(H_k,1,1)) )  (f64, mod 360)
⇒ c ≈ [29,23; 52,80; 109,77; 142,50; 194,77; 264,05; 293,82; 328,36]°
gap_k+ = (c_{k+1} − c_k) mod 360 ; gap_k− = (c_k − c_{k−1}) mod 360
```
(Màu sRGB dùng để định nghĩa **hue**, không giới hạn gamut ảnh: pixel Rec.2020 ngoài sRGB vẫn có hue hợp lệ.)

### 2.3 Trọng số & gate (REQ-P07-03, -04)
```
k = dải sao cho h ∈ [c_k, c_{k+1}) (vòng tròn; tìm bằng so sánh 8 tâm, không bảng)
t = ((h − c_k) mod 360) / gap_k+ ;  w_k = cos²(πt/2) ;  w_{k+1} = 1 − w_k
g_C = ss(0,01; 0,04; C),  ss(e0,e1,x) = u²(3 − 2u), u = clamp((x−e0)/(e1−e0), 0, 1)
```
Ví dụ DEC-037(1): Lab h_ab 48° ≈ Oklab 42,6° ⇒ t = (42,6 − 29,23)/23,57 = 0,567 ⇒ w_Cam = sin²(0,891) = 0,604.

### 2.4 H / S / L (REQ-P07-05..07)
```
(L, a, b) = oklab(rgb) ;  C = √(a² + b²) ;  h = C > 0 ? atan2(b, a) : 0
D_k  = (h_k/100) · 0,3 · (h_k ≥ 0 ? gap_k+ : gap_k−)                  // độ
Δh   = g_C · (w_k·D_k + w_{k+1}·D_{k+1})
σ    = max(0, 1 + g_C·(w_k·s_k + w_{k+1}·s_{k+1})/100)
λ    = E_L · g_C · (w_k·l_k + w_{k+1}·l_{k+1})/100,   E_L = 1,0
h'   = h + Δh ;  C' = σ·C
rgb' = rec2020(L, C' cos h', C' sin h') ;  rgb'' = rgb' · 2^λ
```
Không gập (REQ-P07-05): trên [c_k, c_{k+1}] với g = gap_k+: `dΔh/dh = g_C·(D_{k+1} − D_k)·dw_{k+1}/dh`, `|dw/dh| ≤ π/(2g)`, `|D_{k+1} − D_k| ≤ 0,3g + 0,3g` ⇒ `d(h+Δh)/dh ≥ 1 − 0,6·π/2 = 0,0575`. (D_{k+1} âm dùng gap_{k+1}− = g; D_k dương dùng gap_k+ = g.)
Chi phí: 1 Oklab forward + inverse (đã có cho vibsat — dùng chung kết quả L, a, b khi `HAS_VIBSAT`).

### 2.5 TAT (REQ-P07-10, -11)
- `dev_color_sample`: (x, y) view → nguồn (`map_view_to_source`, P10); đọc ô (2r+1)² từ cache N08 ở level hiển thị (readback ≤ 17² px), áp N09 CPU (không gồm N10/N10D), trung bình **trong Oklab** (a, b, L), tính hue/C, `band_weights·g_C`, `zone_masks(L_p)`. Không có cache N08 (đã evict) ⇒ render L3 ROI CPU (≤ 10 ms).
- `hsl_tat_patch`: `m = max_j w_j`; nếu `m < 0,1` ⇒ trả patch rỗng `{}`; ngược lại với `w_k ≥ 0,1`: `v_k = clamp(cur_k + round(d·w_k/m), −100, 100)`; trả JSON Merge Patch `{hsl:{<band>:{<channel>: v_k}}}` (`Q-P07-06`). UI gửi qua `dev_set_params` với `coalesceKey = "tat"` (1 bước undo cho một lần kéo — P13).

### 2.6 Color grading (N12) — độ sáng cảm nhận
`L_p = perceptual_luma(x) = E(T(clamp(Y, 0, v_max)))` (P06 `curvespace`), Y = 0,2627R + 0,6780G + 0,0593B; xám 18,45 % ⇒ 0,4667.
### 2.7 Mặt nạ grading (REQ-P07-12)
```
β = balance/100 ;  B = blending/100
π = 0,5 − 0,25β ;  c_s = 0,6π ;  c_h = π + 0,4(1 − π) ;  τ = 0,22 + 0,2B
m_s⁰ = 1 − ss(c_s − τ, c_s + τ, L_p) ;  m_h⁰ = ss(c_h − τ, c_h + τ, L_p) ;  m_m⁰ = max(0, 1 − m_s⁰ − m_h⁰)
Σ = m_s⁰ + m_m⁰ + m_h⁰  (≥ 1 luôn đúng) ;  m_z = m_z⁰ / Σ
```
Mặc định (β = 0, B = 0,5): c_s = 0,30, c_h = 0,70, τ = 0,32 ⇒ tại L_p = 0,10 m_s ≈ 0,91, tại L_p = 0,90 m_h ≈ 0,91 (CHG-0048). Balance +100 ⇒ π = 0,25, c_h = 0,55 (vùng sáng mở rộng); −100 ⇒ π = 0,75, c_s = 0,45.
Ghi chú: `max(0,·)` làm m_m⁰ chỉ C⁰ tại điểm m_s⁰ + m_h⁰ = 1 khi hai dốc chồng nhau (B lớn); chuẩn hóa giữ Σ = 1, đạo hàm bị chặn — đủ cho "không bậc thang" (đo banding AC-P07-10). Nếu golden thấy gợn, thay bằng softplus (Q-P07-04).
### 2.8 Tint (REQ-P07-13)
```
dir(h_w) = normalize((a, b) của Oklab(srgb_eotf(hsv(h_w, 1, 1))))      // CPU f64, 4 vector/khung hình
T = κ·[ m_s·(s_s/100)·dir_s + m_m·(s_m/100)·dir_m + m_h·(s_h/100)·dir_h + (s_G/100)·dir_G ],  κ = 0,15
(a', b') = (a, b) + L·T
```
Ví dụ preset CN "Nhật tươi sáng" (Shadows 190°/8): T = 0,012·dir(190°) ⇒ da (C/L ≈ 0,11) vùng tối dịch về cyan ~0,012 L — nhẹ, phù hợp "S 5–15".
### 2.9 Lum grading (REQ-P07-14)
`rgb' = rgb·2^(λ_L·(Σ_z m_z·l_z/100 + l_G/100))`, λ_L = 0,5. Ước lượng đơn điệu: `d log2 Y'/d log2 Y = 1 + λ_L·Σ_z l_z/100·dm_z/dℓ`; với τ ≥ 0,22, `|dm/dL_p| ≤ 3,41`, `dL_p/dℓ ≤ 0,2` (đo trên DRT v1 + sRGB, cực đại quanh ℓ ∈ [−3, 0]) ⇒ cận thô `λ_L·|Σ…| ≤ 0,5·2·3,41·0,2 = 0,68` **không đủ** để chứng minh độ dốc ≥ 0,25 (trường hợp xấu nhất l_s = +100, l_h = −100 dốc cùng chỗ); cận thực tế nhỏ hơn vì m_s, m_h không dốc cùng vùng L_p. Property test (AC-P07-10) là chuẩn; nếu fail ⇒ giảm λ_L hoặc tăng τ_min (ghi trong spike S-P07-1, tăng `impl_version`).
### 2.10 Thứ tự trong N12
mask (từ x vào N12) → tint (Oklab) → lum (nhân). Mặt nạ tính **trước** khi đổi lum để tránh phụ thuộc vòng.

### 2.11 Amount (REQ-P07-16)
- Số: `v = round(v0 + t·(v1 − v0))`, kẹp vào [min, max] schema (BR-003: > 100 ngoại suy có kẹp).
- Wheel: `p_i = s_i·(cos h_i, sin h_i)`; `p = p0 + t(p1 − p0)`; `s = clamp(|p|, 0, 100)`; `h = |p| < 0,5 ? h1 : atan2(p)` (độ, làm tròn 1°). `l` lerp số.

### 2.12 API đo da cho guardrail (không phải REQ của node)
`skin_shift(before: &Image, after: &Image, skin_mask: Option<&Mask>) -> SkinShift{d_hue_deg, d_chroma, de00_p95}` trên pixel thuộc mục tiêu DEC-037(1) (Lab h_ab 42–55°, C* 18–28) hoặc mask da AI; dùng cho TC golden da và SPEC-R06 (BR-013).

### 2.13 Uniform & cache
- `HslParams` 224 B: `centers`, `gap_pos`, `gap_neg`, `hue`, `sat`, `lum` (8 giá trị = 2 × vec4 mỗi mảng) + `consts = (gate_lo, gate_hi, has_hsl, has_vibsat)` + `vibsat` (khi `has_vibsat = 1`, `vibsat_apply` dùng `VibSatParams` 32 B + `SkinBand` trong `color/common.wgsl` của `SPEC-P05`). `GradingParams` 96 B. Chi tiết `contracts/hsl_uniforms.wgsl`.
- Không cache riêng (fusion). Khóa Mega-Pass ext += `hash(hsl, vibrance, saturation)` khi N11 hoạt động, `hash(grading)` khi N12 hoạt động, `hsl_impl = "hsl-v1.0"`, `cg_impl = "cg-v1.1"`, `drt-v1.0` (L_p).

## 3. Contracts
- `contracts/hsl_types.rs` (Rust nguồn — DEC-012), `contracts/hsl_uniforms.wgsl`, `contracts/hsl_grading.schema.json`, IPC `dev_color_sample`/`hsl_tat_patch` (tauri-specta), key i18n §6 spec.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit/Property | tâm dải; phân hoạch/liên tục; gate; H/S/L; không gập; mặt nạ grading; tint/lum; Amount; TAT; layout | TC-UNIT-HSL-001…006, TC-UNIT-CURVE-008…011, TC-UNIT-CURVE-013, TC-UNIT-CG-001, TC-UNIT-CG-002 |
| Golden | da DEC-037 (G3), HSL sweep (G1), preset VN/CN phần HSL/grading (R40), banding gradient | TC-GOLD-HSL-001, TC-GOLD-HSL-002, TC-GOLD-CG-001, TC-GOLD-CG-002 |
| Integration | skip node, fused vs unfused, `dev_color_sample`, parity, NaN | TC-INT-HSL-001, TC-INT-HSL-002, TC-INT-PIPE-004, TC-INT-PIPE-019 |
| Perf | slider → frame, Mega-Pass | TC-PERF-HSL-001 |

## 5. Rollout
- S3: tâm/trọng số/HSL CPU + WGSL; lắp vibsat (P05) vào N11; grading CPU + WGSL; golden.
- S4: TAT (`dev_color_sample` sau P10 `map_view_to_source`), Amount wheel (`lerp_polar`, CHG-007 đã áp), i18n.
- Không đổi schema sidecar (`lerp_polar` và `i18n: null` cho trục wheel đã khớp `SPEC-P02` `params/2`, `REQ-P02-42`, `Q-P07-05`).

## 6. Rủi ro & spike
- Spike S-P07-1 (1 ngày, Opus + Trend Curator): áp 31 preset nghiên cứu (phần HSL/grading) lên G3/G4, chấm mù so mô tả look; tinh chỉnh 0,3·gap, E_L, κ, λ_L, τ_min. Chỉ ghi số liệu.
- Cận đơn điệu lum grading (§2.9) chưa chứng minh chặt — property test là cổng; phương án dự phòng: lum áp trên L_p bằng hàm đơn điệu (cộng có chặn) thay vì nhân.
- Oklab ↔ Rec.2020 với màu ngoài gamut (âm) — `cbrt` lẻ đảm bảo hữu hạn; hue của màu âm có thể "lạ" (chấp nhận, N06 đã nén gamut).
